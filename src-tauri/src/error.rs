use serde::Serialize;

/// Error type returned by every Tauri command.
///
/// Serializes as `{ "kind": "validation" | "io" | "http" | "internal", "message": "..." }`.
#[derive(Debug, thiserror::Error, Serialize)]
#[serde(tag = "kind", content = "message", rename_all = "camelCase")]
pub enum AppError {
    #[error("{0}")]
    Validation(String),
    #[error("{0}")]
    Io(String),
    #[error("{0}")]
    Http(String),
    #[error("{0}")]
    Internal(String),
}

impl AppError {
    pub fn validation(msg: impl Into<String>) -> Self {
        AppError::Validation(msg.into())
    }
}

/// Formats an error followed by its `source()` chain, skipping sources whose
/// text is already contained in the message.
pub fn error_chain(err: &(dyn std::error::Error + 'static)) -> String {
    let mut msg = err.to_string();
    let mut source = err.source();
    while let Some(s) = source {
        let text = s.to_string();
        if !text.is_empty() && !msg.contains(&text) {
            msg.push_str(": ");
            msg.push_str(&text);
        }
        source = s.source();
    }
    msg
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        AppError::Io(error_chain(&e))
    }
}

impl From<reqwest::Error> for AppError {
    fn from(e: reqwest::Error) -> Self {
        AppError::Http(error_chain(&e))
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::Internal(error_chain(&e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_with_kind_and_message() {
        let json = serde_json::to_value(AppError::Validation("bad".into())).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "kind": "validation", "message": "bad" })
        );
        let json = serde_json::to_value(AppError::Io("disk".into())).unwrap();
        assert_eq!(json, serde_json::json!({ "kind": "io", "message": "disk" }));
        let json = serde_json::to_value(AppError::Http("net".into())).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "kind": "http", "message": "net" })
        );
        let json = serde_json::to_value(AppError::Internal("oops".into())).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "kind": "internal", "message": "oops" })
        );
    }

    #[test]
    fn display_is_the_message() {
        assert_eq!(AppError::Validation("x".into()).to_string(), "x");
    }
}
