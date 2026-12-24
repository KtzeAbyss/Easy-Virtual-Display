//! Auto-start on login. Delegates to `auto-launch`, which handles the Windows registry key
//! and the macOS LaunchAgent. The trait is here so a macOS-bound backend can later swap a
//! different implementation.
//!
//! Not `tauri-plugin-autostart`: up to 2.6 it leaves the path in the Run key unquoted, and
//! from 2.7 it registers the app for all users whenever it runs elevated.
//!
//! The OS entry is the source of truth: the user can disable it from Task Manager behind
//! our back, so we only write it when the user flips our own toggle, and read it back at
//! boot instead of re-asserting the persisted setting.

use std::path::Path;

use auto_launch::{AutoLaunch, AutoLaunchBuilder, WindowsEnableMode};
use tauri::{AppHandle, Wry};

use crate::BACKGROUND_ARG;

pub trait LaunchOnLoginBoundary: Send + Sync {
    /// Actual OS state, or `None` when it can't be read.
    fn read(&self) -> Option<bool>;
    fn apply(&self, enabled: bool) -> Result<(), String>;
}

pub fn create(app: AppHandle<Wry>) -> std::sync::Arc<dyn LaunchOnLoginBoundary> {
    std::sync::Arc::new(EntryBoundary {
        app_name: app.package_info().name.clone(),
    })
}

struct EntryBoundary {
    app_name: String,
}

impl EntryBoundary {
    fn entry(&self) -> Result<AutoLaunch, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        build_entry(&self.app_name, &exe)
    }
}

fn build_entry(app_name: &str, exe: &Path) -> Result<AutoLaunch, String> {
    AutoLaunchBuilder::new()
        .set_app_name(app_name)
        .set_app_path(&exe.to_string_lossy())
        .set_args(&[BACKGROUND_ARG])
        .set_windows_enable_mode(WindowsEnableMode::CurrentUser)
        .build()
        .map_err(|e| e.to_string())
}

impl LaunchOnLoginBoundary for EntryBoundary {
    fn read(&self) -> Option<bool> {
        self.entry().ok()?.is_enabled().ok()
    }

    fn apply(&self, enabled: bool) -> Result<(), String> {
        let entry = self.entry()?;
        let result = if enabled {
            entry.enable()
        } else {
            entry.disable()
        };
        result.map_err(|e| e.to_string())
    }
}

/// Boot-time reconciliation. Returns the OS state when known. An entry that is still
/// enabled gets rewritten so its command line tracks the current executable path and
/// launch arguments; `enable()` also clears a Task Manager override, which is harmless
/// here because `read()` only reports `true` when no such override is in effect.
pub fn reconcile_at_boot(boundary: &dyn LaunchOnLoginBoundary) -> Option<bool> {
    let actual = boundary.read()?;
    if actual {
        let _ = boundary.apply(true);
    }
    Some(actual)
}
