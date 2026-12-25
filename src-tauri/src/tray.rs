//! System tray icon + menu. The menu items are built once during setup and their text /
//! enabled / checked state is updated on every snapshot or language change, using Tauri 2's
//! menu types.
//!
//! Click routing:
//!   show              → show the main window
//!   add_display       → backend.add_display()
//!   remove_last       → backend.remove_display(None) (host removes the trailing active one)
//!   keep_screen_on    → toggle AppSettings.keepScreenOn via update_settings
//!   launch_on_login   → toggle AppSettings.launchOnLogin via update_settings
//!   update            → check for an update, or install the one that is available
//!   quit              → quit::request_quit flow (with confirmation dialog if displays active)
//!
//! A failed action is reported in a dialog: the window is usually hidden, so nothing else
//! would tell the user why their click did nothing.
//!
//! Tray icon left-click also shows the main window (parity with `src/main/tray.ts:64`).

use std::sync::Mutex;

use once_cell::sync::OnceCell;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

use crate::app_state::AppRuntime;
use crate::contracts::{
    AppLanguage, AppSettingsPatch, EffectiveLanguage, UpdateState, UpdateStatus,
};
use crate::errors::EasyVirtualDisplayError;
use crate::shell_locales::{format_template, t_error, t_tray, t_update};
use crate::{quit, updates};

pub const TRAY_ITEM_SHOW: &str = "tray_show";
pub const TRAY_ITEM_ADD_DISPLAY: &str = "tray_add_display";
pub const TRAY_ITEM_REMOVE_LAST: &str = "tray_remove_last";
pub const TRAY_ITEM_KEEP_SCREEN_ON: &str = "tray_keep_screen_on";
pub const TRAY_ITEM_LAUNCH_ON_LOGIN: &str = "tray_launch_on_login";
pub const TRAY_ITEM_UPDATE: &str = "tray_update";
pub const TRAY_ITEM_QUIT: &str = "tray_quit";

/// Long-lived references to the menu items so we can update text / checked / enabled
/// state without rebuilding the menu. Stored in a process-singleton because the
/// snapshot/language broadcasters need to reach them from anywhere.
struct TrayHandles {
    show: MenuItem<Wry>,
    add_display: MenuItem<Wry>,
    remove_last: MenuItem<Wry>,
    keep_screen_on: CheckMenuItem<Wry>,
    launch_on_login: CheckMenuItem<Wry>,
    update: MenuItem<Wry>,
    quit: MenuItem<Wry>,
    tray: tauri::tray::TrayIcon<Wry>,
}

static HANDLES: OnceCell<Mutex<TrayHandles>> = OnceCell::new();

pub fn setup(app: &AppHandle<Wry>) -> Result<(), Box<dyn std::error::Error>> {
    let runtime = app
        .try_state::<AppRuntime>()
        .ok_or("AppRuntime must be managed before tray setup")?;
    let lang = runtime.effective_language();
    let settings = runtime.settings_snapshot();

    let show = MenuItem::with_id(
        app,
        TRAY_ITEM_SHOW,
        t_tray(lang, "show"),
        true,
        None::<&str>,
    )?;
    let add_display = MenuItem::with_id(
        app,
        TRAY_ITEM_ADD_DISPLAY,
        t_tray(lang, "add_display"),
        true,
        None::<&str>,
    )?;
    let remove_last = MenuItem::with_id(
        app,
        TRAY_ITEM_REMOVE_LAST,
        t_tray(lang, "remove_last_display"),
        false, // host snapshot starts empty — enable once we have active displays
        None::<&str>,
    )?;
    let keep_screen_on = CheckMenuItem::with_id(
        app,
        TRAY_ITEM_KEEP_SCREEN_ON,
        t_tray(lang, "keep_screen_on"),
        true,
        settings.keep_screen_on,
        None::<&str>,
    )?;
    let launch_on_login = CheckMenuItem::with_id(
        app,
        TRAY_ITEM_LAUNCH_ON_LOGIN,
        t_tray(lang, "launch_on_login"),
        true,
        settings.launch_on_login,
        None::<&str>,
    )?;
    let update = MenuItem::with_id(
        app,
        TRAY_ITEM_UPDATE,
        update_label(lang, &runtime.update_state()),
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(
        app,
        TRAY_ITEM_QUIT,
        t_tray(lang, "quit"),
        true,
        None::<&str>,
    )?;

    let sep_1 = PredefinedMenuItem::separator(app)?;
    let sep_2 = PredefinedMenuItem::separator(app)?;
    let sep_3 = PredefinedMenuItem::separator(app)?;

    let menu = Menu::with_items(
        app,
        &[
            &show,
            &sep_1,
            &add_display,
            &remove_last,
            &sep_2,
            &keep_screen_on,
            &launch_on_login,
            &sep_3,
            &update,
            &quit,
        ],
    )?;

    let tray = TrayIconBuilder::with_id("main")
        .icon(
            app.default_window_icon()
                .ok_or("default window icon missing")?
                .clone(),
        )
        .tooltip(t_tray(lang, "tooltip_inactive"))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(handle_menu_event)
        .on_tray_icon_event(handle_tray_icon_event)
        .build(app)?;

    HANDLES
        .set(Mutex::new(TrayHandles {
            show,
            add_display,
            remove_last,
            keep_screen_on,
            launch_on_login,
            update,
            quit,
            tray,
        }))
        .map_err(|_| "tray handles already initialized")?;

    Ok(())
}

/// Re-render menu labels, checkbox state, enabled state and tooltip from the current
/// state. Called when a host snapshot arrives, the host goes down, or settings or language
/// change.
pub fn refresh(runtime: &AppRuntime) {
    let Some(cell) = HANDLES.get() else {
        return;
    };
    let Ok(guard) = cell.lock() else {
        return;
    };

    // Read under the lock so the last refresh to run always shows the newest state.
    let snapshot = runtime.current_snapshot();
    let lang = snapshot.effective_language;
    let active_count = snapshot.host.displays.iter().filter(|d| d.active).count();

    let _ = guard.show.set_text(t_tray(lang, "show"));
    let _ = guard.add_display.set_text(t_tray(lang, "add_display"));
    let _ = guard
        .remove_last
        .set_text(t_tray(lang, "remove_last_display"));
    let _ = guard.remove_last.set_enabled(active_count > 0);
    let _ = guard
        .keep_screen_on
        .set_text(t_tray(lang, "keep_screen_on"));
    let _ = guard
        .keep_screen_on
        .set_checked(snapshot.settings.keep_screen_on);
    let _ = guard
        .launch_on_login
        .set_text(t_tray(lang, "launch_on_login"));
    let _ = guard
        .launch_on_login
        .set_checked(snapshot.settings.launch_on_login);
    let _ = guard.update.set_text(update_label(lang, &snapshot.update));
    let _ = guard.update.set_enabled(!snapshot.update.status.is_busy());
    let _ = guard.quit.set_text(t_tray(lang, "quit"));

    let mut tooltip = if active_count > 0 {
        format_template(
            t_tray(lang, "tooltip_active"),
            &[("count", &active_count.to_string())],
        )
    } else {
        t_tray(lang, "tooltip_inactive").to_string()
    };
    if snapshot.fallback_error.is_some() {
        tooltip.push('\n');
        tooltip.push_str(t_tray(lang, "tooltip_fallback_failed"));
    }
    if let Some(code) = snapshot.host_error {
        tooltip.push('\n');
        tooltip.push_str(t_error(lang, code));
    }
    // Last, as Windows cuts from the end and the lines above matter more.
    if let (UpdateStatus::Available, Some(version)) =
        (snapshot.update.status, &snapshot.update.version)
    {
        tooltip.push('\n');
        tooltip.push_str(&format_template(
            t_update(lang, "tooltip_available"),
            &[("version", version)],
        ));
    }
    let _ = guard.tray.set_tooltip(Some(tooltip));

    // Discourage callers that have a stale AppLanguage::System leftover from drifting.
    debug_assert!(matches!(
        snapshot.settings.language,
        AppLanguage::System | AppLanguage::En | AppLanguage::ZhCn
    ));
}

/// Hide or show the icon, for an exit that skips the usual cleanup.
pub fn set_visible(visible: bool) {
    if let Some(Ok(guard)) = HANDLES.get().map(|cell| cell.lock()) {
        let _ = guard.tray.set_visible(visible);
    }
}

fn update_label(lang: EffectiveLanguage, update: &UpdateState) -> String {
    match (update.status, &update.version) {
        (UpdateStatus::Available, Some(version)) => {
            format_template(t_update(lang, "tray_install"), &[("version", version)])
        }
        (UpdateStatus::Checking, _) => t_update(lang, "tray_checking").to_string(),
        (UpdateStatus::Downloading | UpdateStatus::Installing, _) => {
            t_update(lang, "tray_installing").to_string()
        }
        _ => t_update(lang, "tray_check").to_string(),
    }
}

fn handle_menu_event(app: &AppHandle<Wry>, event: tauri::menu::MenuEvent) {
    let id = event.id().as_ref().to_string();
    match id.as_str() {
        TRAY_ITEM_SHOW => show_main_window(app),
        TRAY_ITEM_ADD_DISPLAY => spawn_add_display(app.clone()),
        TRAY_ITEM_REMOVE_LAST => spawn_remove_last(app.clone()),
        TRAY_ITEM_KEEP_SCREEN_ON => spawn_toggle_keep_screen_on(app.clone()),
        TRAY_ITEM_LAUNCH_ON_LOGIN => spawn_toggle_launch_on_login(app.clone()),
        TRAY_ITEM_UPDATE => spawn_update(app.clone()),
        TRAY_ITEM_QUIT => quit::request_quit(app.clone()),
        _ => {}
    }
}

fn handle_tray_icon_event(tray: &tauri::tray::TrayIcon<Wry>, event: TrayIconEvent) {
    if let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state: MouseButtonState::Up,
        ..
    } = event
    {
        show_main_window(tray.app_handle());
    }
}

fn show_main_window(app: &AppHandle<Wry>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn spawn_add_display(app: AppHandle<Wry>) {
    tauri::async_runtime::spawn(async move {
        let Some(runtime) = app.try_state::<AppRuntime>() else {
            return;
        };
        if let Err(e) = runtime.backend.add_display().await {
            let title = t_tray(runtime.effective_language(), "add_display");
            show_failure(&app, runtime.inner(), title, &e);
        }
    });
}

fn spawn_remove_last(app: AppHandle<Wry>) {
    tauri::async_runtime::spawn(async move {
        let Some(runtime) = app.try_state::<AppRuntime>() else {
            return;
        };
        if let Err(e) = runtime.backend.remove_display(None).await {
            let title = t_tray(runtime.effective_language(), "remove_last_display");
            show_failure(&app, runtime.inner(), title, &e);
        }
    });
}

fn spawn_toggle_keep_screen_on(app: AppHandle<Wry>) {
    tauri::async_runtime::spawn(async move {
        toggle_setting(&app, "keep_screen_on", |patch, current| {
            patch.keep_screen_on = Some(!current.keep_screen_on);
        })
        .await;
    });
}

fn spawn_toggle_launch_on_login(app: AppHandle<Wry>) {
    tauri::async_runtime::spawn(async move {
        toggle_setting(&app, "launch_on_login", |patch, current| {
            patch.launch_on_login = Some(!current.launch_on_login);
        })
        .await;
    });
}

/// One item for the whole update: check, then offer to install what was found.
fn spawn_update(app: AppHandle<Wry>) {
    tauri::async_runtime::spawn(async move {
        let Some(runtime) = app.try_state::<AppRuntime>() else {
            return;
        };
        let runtime = runtime.inner();
        if let Err(e) = check_and_install(&app, runtime).await {
            let title = t_update(runtime.effective_language(), "title");
            show_failure(&app, runtime, title, &e);
        }
    });
}

async fn check_and_install(
    app: &AppHandle<Wry>,
    runtime: &AppRuntime,
) -> Result<(), EasyVirtualDisplayError> {
    if runtime.update_state().status != UpdateStatus::Available {
        updates::check(app, runtime).await?;
    }
    match runtime.update_state().status {
        UpdateStatus::Available => updates::install(app, runtime, true).await,
        UpdateStatus::UpToDate => {
            let lang = runtime.effective_language();
            app.dialog()
                .message(t_update(lang, "up_to_date"))
                .title(t_update(lang, "title"))
                .kind(MessageDialogKind::Info)
                .show(|_| {});
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Common path for the two boolean tray toggles. Goes through the same settings path as
/// the renderer; on failure the menu re-syncs, undoing the checkbox's own toggle.
async fn toggle_setting<F>(app: &AppHandle<Wry>, item: &str, build_patch: F)
where
    F: FnOnce(&mut AppSettingsPatch, &crate::contracts::AppSettings),
{
    let Some(runtime) = app.try_state::<AppRuntime>() else {
        return;
    };
    let mut patch = AppSettingsPatch::default();
    build_patch(&mut patch, &runtime.settings_snapshot());

    if let Err(e) = crate::commands::apply_settings_patch(app, runtime.inner(), patch).await {
        refresh(runtime.inner());
        let title = t_tray(runtime.effective_language(), item);
        show_failure(app, runtime.inner(), title, &e);
    }
}

/// `title` names the menu item that was clicked.
fn show_failure(
    app: &AppHandle<Wry>,
    runtime: &AppRuntime,
    title: &str,
    error: &EasyVirtualDisplayError,
) {
    // The dialog must stay reachable if a viewer grabbed the pointer in the meantime.
    runtime.viewers.release_input();
    let lang = runtime.effective_language();
    app.dialog()
        .message(t_error(lang, error.code))
        .title(title)
        .kind(MessageDialogKind::Error)
        .show(|_| {});
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::EasyVirtualDisplayErrorCode;

    /// Windows cuts the tooltip of an icon like ours at 63 characters.
    #[test]
    fn failure_tooltips_fit() {
        for lang in [EffectiveLanguage::En, EffectiveLanguage::ZhCn] {
            for line in [
                t_tray(lang, "tooltip_fallback_failed"),
                t_error(lang, EasyVirtualDisplayErrorCode::NativeHostUnavailable),
                t_error(lang, EasyVirtualDisplayErrorCode::DriverError),
                &format_template(
                    t_update(lang, "tooltip_available"),
                    &[("version", "10.20.30-beta.40")],
                ),
            ] {
                let tooltip = format!("{}\n{line}", t_tray(lang, "tooltip_inactive"));
                assert!(tooltip.encode_utf16().count() <= 63, "{tooltip}");
            }
        }
    }
}
