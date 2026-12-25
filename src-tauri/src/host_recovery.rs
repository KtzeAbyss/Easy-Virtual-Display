//! Keeps the tray and the renderer truthful when the native host goes down.
//!
//! The host's displays disappear with it, so an unexpected exit is answered with one
//! automatic restart: its first snapshot then shows what is really there and lets the
//! fallback display kick in. If that is not possible, the host is published as down and
//! the next user action, or Retry in the window, starts it again.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, Wry};

use crate::app_state::AppRuntime;
use crate::errors::EasyVirtualDisplayErrorCode;
use crate::host::StdioJsonRpcBackend;
use crate::tray;

/// Signing out of Windows ends the host too; wait so as not to spawn a new one into that.
const RESTART_DELAY: Duration = Duration::from_secs(1);
/// A host that exits again this soon after a restart is left down.
const RESTART_COOLDOWN: Duration = Duration::from_secs(60);

pub fn watch(app: &AppHandle<Wry>, backend: &StdioJsonRpcBackend) {
    let failure_app = app.clone();
    backend.set_start_failure_listener(Arc::new(move |session_id, error| {
        eprintln!("native host failed to start: {error}");
        publish_down(&failure_app, session_id, error.code);
    }));

    let exit_app = app.clone();
    let last_restart = Mutex::new(None);
    backend.set_exit_listener(Arc::new(move |session_id, error| {
        eprintln!("{error} {:?}", error.details);
        let may_restart = claim_restart(
            &mut last_restart.lock().expect("last restart poisoned"),
            Instant::now(),
        );
        if !may_restart {
            publish_down(&exit_app, session_id, error.code);
            return;
        }
        let app = exit_app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(RESTART_DELAY).await;
            if let Some(runtime) = app.try_state::<AppRuntime>() {
                // Success publishes a snapshot; failure reaches the listener above.
                let _ = runtime.backend.start().await;
            }
        });
    }));
}

fn publish_down(app: &AppHandle<Wry>, session_id: u64, code: EasyVirtualDisplayErrorCode) {
    if let Some(runtime) = app.try_state::<AppRuntime>() {
        runtime.publish_host_down(app, session_id, code);
        tray::refresh(runtime.inner());
    }
}

fn claim_restart(last_restart: &mut Option<Instant>, now: Instant) -> bool {
    if last_restart.is_some_and(|last| now.duration_since(last) < RESTART_COOLDOWN) {
        return false;
    }
    *last_restart = Some(now);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restarts_once_per_cooldown() {
        let mut last = None;
        let start = Instant::now();
        assert!(claim_restart(&mut last, start));
        assert!(!claim_restart(&mut last, start + RESTART_COOLDOWN / 2));
        assert!(claim_restart(&mut last, start + RESTART_COOLDOWN));
    }
}
