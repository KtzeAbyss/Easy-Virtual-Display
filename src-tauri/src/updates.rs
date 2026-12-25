//! In-app updates: check GitHub Releases, then download, verify and run the new installer.
//!
//! Checks may run on their own, installing never does: it ends every virtual display, and
//! with them any streaming session, so it always starts from a click. State travels in the
//! app snapshot, which keeps the tray and the window in step.

use std::path::Path;
use std::time::{Duration, Instant, SystemTime};
use std::{fs, io};

use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_updater::{Updater, UpdaterExt};

use crate::app_state::AppRuntime;
use crate::contracts::{UpdateState, UpdateStatus};
use crate::errors::{EasyVirtualDisplayError, EasyVirtualDisplayErrorCode};
use crate::shell_locales::{format_template, t_update};
use crate::{quit, tray, BACKGROUND_ARG, UPDATED_ARG};

const RELEASES_URL: &str = "https://github.com/KtzeAbyss/Easy-Virtual-Display/releases";

/// GitHub resolves `latest` to the newest release that is not a pre-release.
const STABLE_MANIFEST: &str = "latest/download/latest.json";
/// Refreshed by `.github/workflows/update-channel.yml` whenever any release is published.
const BETA_MANIFEST: &str = "download/update-channel/beta.json";

/// Set at build time to rehearse an update against another server.
const MANIFEST_OVERRIDE: Option<&str> = option_env!("EVD_UPDATE_MANIFEST");

/// Leaves login and host startup alone.
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(30);
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// How often to look whether a check is due, which is also the pause after a failed one.
const POLL_INTERVAL: Duration = Duration::from_secs(60 * 60);

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Per read, so a slow download may take as long as it needs but a stalled one ends.
const READ_TIMEOUT: Duration = Duration::from_secs(30);

pub fn watch(app: &AppHandle<Wry>) {
    // A development build would only ever offer to replace itself with a release.
    if cfg!(debug_assertions) {
        return;
    }
    let app = app.clone();
    let started = SystemTime::now();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK_DELAY).await;
        // By now the installer that started this version has ended and released its file.
        let app_name = app.package_info().name.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            remove_old_installers(&std::env::temp_dir(), &app_name, started);
        })
        .await;

        let mut last_check: Option<Instant> = None;
        loop {
            let due = last_check.is_none_or(|last| last.elapsed() >= CHECK_INTERVAL);
            if let Some(runtime) = app.try_state::<AppRuntime>() {
                if due && runtime.settings_snapshot().auto_check_updates {
                    match check(&app, runtime.inner()).await {
                        Ok(()) => last_check = Some(Instant::now()),
                        Err(error) => eprintln!("{error} {:?}", error.details),
                    }
                }
            }
            tokio::time::sleep(POLL_INTERVAL).await;
        }
    });
}

/// Look for a newer version and publish the outcome. Does nothing while another check or an
/// install is running.
pub async fn check(
    app: &AppHandle<Wry>,
    runtime: &AppRuntime,
) -> Result<(), EasyVirtualDisplayError> {
    let Some(previous) = runtime.try_begin_update(UpdateStatus::Checking) else {
        return Ok(());
    };
    publish(app, runtime);

    let found = match updater(app) {
        Ok(updater) => updater.check().await,
        Err(error) => Err(error),
    };
    let (state, result) = match found {
        Ok(Some(update)) => (UpdateState::available(update.version), Ok(())),
        Ok(None) => (UpdateState::of(UpdateStatus::UpToDate), Ok(())),
        Err(error) => (previous, Err(check_failed(error))),
    };
    runtime.set_update_state(state);
    publish(app, runtime);
    result
}

/// Download and install the available update. On success the process ends here and the
/// installer starts the new version; returning `Ok` means the user cancelled or there was
/// nothing to do.
///
/// `ask` always asks first. Without it, the user is asked only when displays would be lost.
pub async fn install(
    app: &AppHandle<Wry>,
    runtime: &AppRuntime,
    ask: bool,
) -> Result<(), EasyVirtualDisplayError> {
    let Some(previous) = runtime.try_begin_update(UpdateStatus::Downloading) else {
        return Ok(());
    };
    publish(app, runtime);
    let result = download_and_install(app, runtime, ask, &previous).await;
    runtime.set_update_state(match &result {
        Ok(Some(state)) => state.clone(),
        _ => previous,
    });
    publish(app, runtime);
    result.map(|_| ())
}

/// Returns the state to publish when it differs from the one before the attempt.
async fn download_and_install(
    app: &AppHandle<Wry>,
    runtime: &AppRuntime,
    ask: bool,
    previous: &UpdateState,
) -> Result<Option<UpdateState>, EasyVirtualDisplayError> {
    let agreed_to_lose = active_displays(runtime);
    if ask || agreed_to_lose > 0 {
        let version = previous.version.as_deref().unwrap_or_default();
        if !confirm(app, runtime, version, agreed_to_lose).await {
            return Ok(None);
        }
    }

    // Ask again rather than keep the earlier answer: it may be a day old by now.
    let found = match updater(app) {
        Ok(updater) => updater.check().await,
        Err(error) => Err(error),
    };
    let Some(update) = found.map_err(check_failed)? else {
        return Ok(Some(UpdateState::of(UpdateStatus::UpToDate)));
    };

    let mut received = 0u64;
    let mut shown = None;
    let bytes = update
        .download(
            |chunk, total| {
                received += chunk as u64;
                let progress = percent(received, total);
                if progress != shown {
                    shown = progress;
                    runtime.set_update_state(UpdateState {
                        status: UpdateStatus::Downloading,
                        version: Some(update.version.clone()),
                        progress,
                    });
                    runtime.republish_snapshot(app);
                }
            },
            || {},
        )
        .await
        .map_err(install_failed)?;

    // A display added during the download was not part of what the user agreed to.
    let active = active_displays(runtime);
    if active > agreed_to_lose && !confirm(app, runtime, &update.version, active).await {
        return Ok(Some(UpdateState::available(update.version)));
    }

    runtime.set_update_state(UpdateState {
        status: UpdateStatus::Installing,
        version: Some(update.version.clone()),
        progress: None,
    });
    publish(app, runtime);

    // The installer cannot replace the host while it runs.
    quit::shut_down_host(runtime, active_displays(runtime) > 0).await;
    // Ending the process this way skips the cleanup that would remove the icon.
    tray::set_visible(false);

    let outcome = tauri::async_runtime::spawn_blocking(move || update.install(bytes)).await;

    // Still here, so the installer did not start.
    tray::set_visible(true);
    let _ = runtime.backend.start().await;
    match outcome {
        Ok(Ok(())) => Ok(None),
        Ok(Err(error)) => Err(install_failed(error)),
        Err(error) => Err(install_failed(error)),
    }
}

/// The page describing the available version, or all releases when there is none.
pub fn release_page(state: &UpdateState) -> String {
    match &state.version {
        Some(version) => format!("{RELEASES_URL}/tag/v{version}"),
        None => RELEASES_URL.to_string(),
    }
}

fn updater(app: &AppHandle<Wry>) -> tauri_plugin_updater::Result<Updater> {
    let window_open = app
        .get_webview_window("main")
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false);
    let manifest = match MANIFEST_OVERRIDE {
        Some(url) => url.to_string(),
        None => manifest_url(!app.package_info().version.pre.is_empty()),
    };
    app.updater_builder()
        .endpoints(vec![manifest.parse()?])?
        .configure_client(|client| {
            client
                .connect_timeout(CONNECT_TIMEOUT)
                .read_timeout(READ_TIMEOUT)
        })
        // By default the new version gets this process's arguments, so an app that was
        // started at login would vanish into the tray while its user is watching.
        .restart_after_install(false)
        .installer_args(["/R", "/ARGS", restart_arg(window_open)])
        .build()
}

fn manifest_url(prerelease: bool) -> String {
    let manifest = if prerelease {
        BETA_MANIFEST
    } else {
        STABLE_MANIFEST
    };
    format!("{RELEASES_URL}/{manifest}")
}

fn restart_arg(window_open: bool) -> &'static str {
    if window_open {
        UPDATED_ARG
    } else {
        BACKGROUND_ARG
    }
}

fn percent(received: u64, total: Option<u64>) -> Option<u8> {
    let total = total.filter(|total| *total > 0)?;
    Some((received.min(total) * 100 / total) as u8)
}

/// The updater plugin leaves each installer in the temp folder, as it has to outlive the app
/// that starts it. Only folders from before `started` go, so an update in progress is safe.
/// Whatever cannot be removed is left for the next start.
fn remove_old_installers(temp: &Path, app_name: &str, started: SystemTime) {
    let Ok(entries) = fs::read_dir(temp) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(installer) = name.to_str().and_then(|dir| installer_in(dir, app_name)) else {
            continue;
        };
        // This metadata does not follow links, so a linked folder is not a folder here.
        let is_old = entry.metadata().is_ok_and(|meta| {
            meta.is_dir() && meta.modified().is_ok_and(|modified| modified < started)
        });
        if is_old {
            if let Err(error) = remove_installer_dir(&entry.path(), &installer) {
                eprintln!("Could not remove an old installer: {error}");
            }
        }
    }
}

/// The installer's file name if `dir` is named the way the plugin does it:
/// `<app>-<version>-updater-<random>`, holding `<app>-<version>-installer.exe`.
fn installer_in(dir: &str, app_name: &str) -> Option<String> {
    let (version, random) = dir
        .strip_prefix(app_name)?
        .strip_prefix('-')?
        .rsplit_once("-updater-")?;
    let plausible = version.starts_with(|c: char| c.is_ascii_digit())
        && !random.is_empty()
        && random.chars().all(|c| c.is_ascii_alphanumeric());
    plausible.then(|| format!("{app_name}-{version}-installer.exe"))
}

/// Leaves the folder alone if it holds anything but the installer.
fn remove_installer_dir(dir: &Path, installer: &str) -> io::Result<()> {
    let files = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
    if files.iter().any(|file| file.file_name() != installer) {
        return Ok(());
    }
    for file in files {
        fs::remove_file(file.path())?;
    }
    fs::remove_dir(dir)
}

fn active_displays(runtime: &AppRuntime) -> usize {
    let host = runtime.published_host();
    host.displays.iter().filter(|d| d.active).count()
}

fn publish(app: &AppHandle<Wry>, runtime: &AppRuntime) {
    runtime.republish_snapshot(app);
    tray::refresh(runtime);
}

fn check_failed(error: impl std::fmt::Display) -> EasyVirtualDisplayError {
    failed(
        EasyVirtualDisplayErrorCode::UpdateCheckFailed,
        "Could not check for updates.",
        error,
    )
}

fn install_failed(error: impl std::fmt::Display) -> EasyVirtualDisplayError {
    failed(
        EasyVirtualDisplayErrorCode::UpdateInstallFailed,
        "Could not install the update.",
        error,
    )
}

fn failed(
    code: EasyVirtualDisplayErrorCode,
    message: &str,
    error: impl std::fmt::Display,
) -> EasyVirtualDisplayError {
    EasyVirtualDisplayError::new(code, message)
        .with_detail("reason", serde_json::Value::String(error.to_string()))
}

async fn confirm(app: &AppHandle<Wry>, runtime: &AppRuntime, version: &str, active: usize) -> bool {
    // The dialog must stay reachable if a viewer grabbed the pointer.
    runtime.viewers.release_input();
    let lang = runtime.effective_language();
    let mut body = format_template(t_update(lang, "confirm_message"), &[("version", version)]);
    if active > 0 {
        let key = if active == 1 {
            "confirm_displays"
        } else {
            "confirm_displays_plural"
        };
        body.push_str("\n\n");
        body.push_str(&format_template(
            t_update(lang, key),
            &[("count", &active.to_string())],
        ));
    }

    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .message(body)
        .title(t_update(lang, "title"))
        .kind(if active > 0 {
            MessageDialogKind::Warning
        } else {
            MessageDialogKind::Info
        })
        .buttons(MessageDialogButtons::OkCancelCustom(
            t_update(lang, "confirm_button").to_string(),
            t_update(lang, "cancel").to_string(),
        ))
        .show(move |confirmed| {
            let _ = tx.send(confirmed);
        });
    rx.await.unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_prereleases_follow_the_beta_channel() {
        assert_eq!(
            manifest_url(false),
            "https://github.com/KtzeAbyss/Easy-Virtual-Display/releases/latest/download/latest.json"
        );
        assert_eq!(
            manifest_url(true),
            "https://github.com/KtzeAbyss/Easy-Virtual-Display/releases/download/update-channel/beta.json"
        );
    }

    #[test]
    fn the_new_version_comes_back_the_way_the_old_one_left() {
        assert_eq!(restart_arg(true), UPDATED_ARG);
        assert_eq!(restart_arg(false), BACKGROUND_ARG);
    }

    #[test]
    fn progress_needs_a_known_size() {
        assert_eq!(percent(10, None), None);
        assert_eq!(percent(10, Some(0)), None);
        assert_eq!(percent(1, Some(3)), Some(33));
        assert_eq!(percent(5, Some(3)), Some(100));
    }

    #[test]
    fn the_release_page_follows_the_available_version() {
        assert_eq!(release_page(&UpdateState::default()), RELEASES_URL);
        assert_eq!(
            release_page(&UpdateState::available("0.3.0".into())),
            format!("{RELEASES_URL}/tag/v0.3.0")
        );
    }

    const APP: &str = "EasyVirtualDisplay";

    /// A stand-in for the temp folder, removed again when the test ends.
    struct TempFolder(std::path::PathBuf);

    impl TempFolder {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("evd-test-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn add(&self, dir: &str, files: &[&str]) -> std::path::PathBuf {
            let path = self.0.join(dir);
            fs::create_dir(&path).unwrap();
            for file in files {
                fs::write(path.join(file), "x").unwrap();
            }
            path
        }

        fn clean(&self) {
            let later = SystemTime::now() + Duration::from_secs(60);
            remove_old_installers(&self.0, APP, later);
        }
    }

    impl Drop for TempFolder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn installers_of_earlier_updates_are_removed() {
        let temp = TempFolder::new();
        let stable = temp.add(
            "EasyVirtualDisplay-0.3.0-updater-nwKcpV",
            &["EasyVirtualDisplay-0.3.0-installer.exe"],
        );
        let beta = temp.add(
            "EasyVirtualDisplay-0.4.0-beta.1-updater-fv4Oz8",
            &["EasyVirtualDisplay-0.4.0-beta.1-installer.exe"],
        );
        let empty = temp.add("EasyVirtualDisplay-0.3.0-updater-a1B2c3", &[]);

        temp.clean();

        assert!(!stable.exists() && !beta.exists() && !empty.exists());
    }

    #[test]
    fn anything_else_in_the_temp_folder_stays() {
        let temp = TempFolder::new();
        let installer = "EasyVirtualDisplay-0.3.0-installer.exe";
        let kept = [
            // Another app, a missing version, and names the plugin would not produce.
            temp.add("OtherApp-0.3.0-updater-nwKcpV", &[installer]),
            temp.add("EasyVirtualDisplay-updater-nwKcpV", &[installer]),
            temp.add("EasyVirtualDisplay-0.3.0-updater-", &[installer]),
            temp.add("EasyVirtualDisplay-0.3.0-updater-my notes", &[installer]),
            temp.add("EasyVirtualDisplay-0.3.0", &[installer]),
            // The right name, but not only the installer inside.
            temp.add(
                "EasyVirtualDisplay-0.3.0-updater-aaaaaa",
                &[installer, "notes.txt"],
            ),
            temp.add(
                "EasyVirtualDisplay-0.3.0-updater-bbbbbb",
                &["EasyVirtualDisplay-0.2.0-installer.exe"],
            ),
        ];
        let file = temp.0.join("EasyVirtualDisplay-0.3.0-updater-cccccc");
        fs::write(&file, "x").unwrap();

        temp.clean();

        for dir in kept {
            assert!(fs::read_dir(&dir).unwrap().count() > 0, "{dir:?}");
        }
        assert_eq!(
            fs::read_dir(temp.0.join("EasyVirtualDisplay-0.3.0-updater-aaaaaa"))
                .unwrap()
                .count(),
            2
        );
        assert!(file.exists());
    }

    #[test]
    fn an_update_started_by_this_process_is_left_alone() {
        let temp = TempFolder::new();
        let started = SystemTime::now() - Duration::from_secs(60);
        let current = temp.add(
            "EasyVirtualDisplay-0.3.0-updater-nwKcpV",
            &["EasyVirtualDisplay-0.3.0-installer.exe"],
        );

        remove_old_installers(&temp.0, APP, started);

        assert!(current
            .join("EasyVirtualDisplay-0.3.0-installer.exe")
            .exists());
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_installer_is_left_for_the_next_start() {
        use std::os::windows::fs::OpenOptionsExt;

        let temp = TempFolder::new();
        let name = "EasyVirtualDisplay-0.3.0-installer.exe";
        let locked = temp.add("EasyVirtualDisplay-0.3.0-updater-aaaaaa", &[name]);
        let free = temp.add("EasyVirtualDisplay-0.3.0-updater-bbbbbb", &[name]);
        let handle = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(locked.join(name))
            .unwrap();

        temp.clean();
        assert!(locked.join(name).exists() && !free.exists());

        drop(handle);
        temp.clean();
        assert!(!locked.exists());
    }
}
