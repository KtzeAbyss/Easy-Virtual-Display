use std::fmt;

use serde::{Deserialize, Serialize};

use crate::contracts::ErrorDetails;

/// Mirrors `src/shared/errors.ts:EASY_VIRTUAL_DISPLAY_ERROR_CODES`. Order does not matter; the
/// `snake_case` rename keeps the JSON identical to the TypeScript union.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EasyVirtualDisplayErrorCode {
    DriverNotInstalled,
    DriverDisabled,
    DriverRestartRequired,
    DriverError,
    LimitExceeded,
    DisplayNotFound,
    UnsupportedMode,
    AdminCancelled,
    DriverInstallerMissing,
    DriverUninstallFailed,
    DriverUninstallNotInstalled,
    NativeHostUnavailable,
    ConfigApplyTimeout,
    ViewerUnsupported,
    ViewerStartFailed,
    LaunchOnLoginFailed,
    SettingsSaveFailed,
    UpdateCheckFailed,
    UpdateInstallFailed,
}

/// The wire-level error shape the renderer sees when a Tauri command rejects.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EasyVirtualDisplayError {
    pub code: EasyVirtualDisplayErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub details: Option<ErrorDetails>,
}

impl EasyVirtualDisplayError {
    pub fn new(code: EasyVirtualDisplayErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            details: None,
        }
    }

    pub fn with_details(mut self, details: ErrorDetails) -> Self {
        self.details = Some(details);
        self
    }

    pub fn with_detail(mut self, key: impl Into<String>, value: serde_json::Value) -> Self {
        self.details
            .get_or_insert_with(ErrorDetails::new)
            .insert(key.into(), value);
        self
    }
}

impl fmt::Display for EasyVirtualDisplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for EasyVirtualDisplayError {}

impl From<EasyVirtualDisplayError> for serde_json::Value {
    fn from(value: EasyVirtualDisplayError) -> Self {
        serde_json::to_value(value).unwrap_or(serde_json::Value::Null)
    }
}

/// Map a raw JSON-RPC error payload (the `error` object inside the response) into our
/// renderer-facing error. The .NET host's `HostErrorMapper.Normalize` already produces an
/// `{ code, message, details? }` shape inside `error.data`; we just lift that.
pub fn parse_rpc_error(error: &serde_json::Value) -> EasyVirtualDisplayError {
    if let Some(data) = error.get("data") {
        if let Ok(parsed) = serde_json::from_value::<EasyVirtualDisplayError>(data.clone()) {
            return parsed;
        }
    }

    let message = error
        .get("message")
        .and_then(|v| v.as_str())
        .unwrap_or("Native host returned an error response.")
        .to_string();
    EasyVirtualDisplayError::new(EasyVirtualDisplayErrorCode::DriverError, message)
}

/// Parses a JSON `{ code, message, details? }` blob coming out of an elevated process's
/// stderr. If parsing fails or the code isn't one of ours, falls back to the supplied
/// `fallback_code` with `payload.trim()` as the message (or `fallback_message` when the
/// payload is empty). Mirrors `src/main/errors.ts:parseSerializedError`.
pub fn parse_serialized_error(
    payload: &str,
    fallback_code: EasyVirtualDisplayErrorCode,
    fallback_message: &str,
) -> EasyVirtualDisplayError {
    let trimmed = payload.trim();
    if trimmed.is_empty() {
        return EasyVirtualDisplayError::new(fallback_code, fallback_message.to_string());
    }

    if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let Ok(parsed) = serde_json::from_value::<EasyVirtualDisplayError>(value.clone()) {
            return parsed;
        }
        if let Some(msg) = value.get("message").and_then(|m| m.as_str()) {
            if !msg.is_empty() {
                return EasyVirtualDisplayError::new(fallback_code, msg.to_string());
            }
        }
    }

    EasyVirtualDisplayError::new(fallback_code, trimmed.to_string())
}

/// Mirrors `src/main/errors.ts:isUserCancelledElevation`.
pub fn is_user_cancelled_elevation(payload: &str) -> bool {
    let p = payload.to_ascii_lowercase();
    p.contains("canceled by the user")
        || p.contains("cancelled by the user")
        || p.contains("operation was canceled")
        || p.contains("operation was cancelled")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_serializes_as_camelcase_object() {
        let err = EasyVirtualDisplayError::new(
            EasyVirtualDisplayErrorCode::NativeHostUnavailable,
            "missing",
        )
        .with_detail("stderr", serde_json::json!("oops"));

        let json = serde_json::to_string(&err).unwrap();
        assert!(json.contains("\"code\":\"native_host_unavailable\""));
        assert!(json.contains("\"message\":\"missing\""));
        assert!(json.contains("\"details\":{\"stderr\":\"oops\"}"));
    }

    #[test]
    fn error_without_details_omits_field() {
        let err = EasyVirtualDisplayError::new(
            EasyVirtualDisplayErrorCode::NativeHostUnavailable,
            "down",
        );
        let json = serde_json::to_string(&err).unwrap();
        assert!(!json.contains("details"));
    }

    #[test]
    fn parse_rpc_error_lifts_data_field() {
        let payload = serde_json::json!({
            "code": -32000,
            "message": "outer",
            "data": {
                "code": "driver_not_installed",
                "message": "Driver is missing.",
            }
        });
        let parsed = parse_rpc_error(&payload);
        assert_eq!(parsed.code, EasyVirtualDisplayErrorCode::DriverNotInstalled);
        assert_eq!(parsed.message, "Driver is missing.");
    }

    #[test]
    fn parse_rpc_error_falls_back_to_driver_error() {
        let payload = serde_json::json!({
            "code": -32601,
            "message": "Method not found"
        });
        let parsed = parse_rpc_error(&payload);
        assert_eq!(parsed.code, EasyVirtualDisplayErrorCode::DriverError);
        assert_eq!(parsed.message, "Method not found");
    }

    #[test]
    fn parse_serialized_error_lifts_known_code_from_json() {
        let payload = r#"{"code":"driver_installer_missing","message":"Missing installer"}"#;
        let err = parse_serialized_error(
            payload,
            EasyVirtualDisplayErrorCode::DriverError,
            "fallback",
        );
        assert_eq!(
            err.code,
            EasyVirtualDisplayErrorCode::DriverInstallerMissing
        );
        assert_eq!(err.message, "Missing installer");
    }

    #[test]
    fn parse_serialized_error_falls_back_when_json_lacks_known_code() {
        let payload = r#"{"foo":"bar","message":"raw text"}"#;
        let err = parse_serialized_error(
            payload,
            EasyVirtualDisplayErrorCode::DriverError,
            "fallback",
        );
        assert_eq!(err.code, EasyVirtualDisplayErrorCode::DriverError);
        assert_eq!(err.message, "raw text");
    }

    #[test]
    fn parse_serialized_error_uses_raw_payload_when_not_json() {
        let payload = "Access is denied.";
        let err = parse_serialized_error(
            payload,
            EasyVirtualDisplayErrorCode::DriverUninstallFailed,
            "fallback",
        );
        assert_eq!(err.code, EasyVirtualDisplayErrorCode::DriverUninstallFailed);
        assert_eq!(err.message, "Access is denied.");
    }

    #[test]
    fn parse_serialized_error_returns_fallback_for_empty_payload() {
        let err = parse_serialized_error(
            "   ",
            EasyVirtualDisplayErrorCode::DriverError,
            "default message",
        );
        assert_eq!(err.code, EasyVirtualDisplayErrorCode::DriverError);
        assert_eq!(err.message, "default message");
    }

    #[test]
    fn user_cancelled_elevation_recognizes_variants() {
        assert!(is_user_cancelled_elevation(
            "The operation was canceled by the user."
        ));
        assert!(is_user_cancelled_elevation(
            "Operation was cancelled by the user"
        ));
        assert!(!is_user_cancelled_elevation("some other error"));
    }
}
