//! Types for the Secret Scanner tool, shared with the frontend over Tauri.

use serde::Serialize;

/// How sure we are that a finding is worth attention.
///
/// - `High`: a known provider key format (AWS, GitHub, Stripe, a PEM private key, a JWT…). Very few
///   false positives.
/// - `Medium`: a generic high-entropy string next to a secret-like keyword, or a key/keystore file
///   that may carry a private key. Noisier; worth a look.
/// - `Low`: informational — a public certificate file or a deep-link scheme. Attack surface and
///   inventory, not a leak by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Confidence {
    High,
    Medium,
    Low,
}

/// What kind of thing a finding is, so the UI can group and filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    /// A credential or key (API key, token, private key, high-entropy secret).
    Secret,
    /// A certificate, certificate bundle, or keystore file.
    Certificate,
    /// A deep-link / custom URL scheme handler (e.g. `android:scheme="bbapp"`).
    DeepLink,
}

/// One finding, located in a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub category: Category,
    /// Human-readable rule name, e.g. "AWS Access Key ID", "Certificate file", "Deep link scheme".
    pub rule: String,
    /// Path relative to the scanned root (forward slashes).
    pub file: String,
    /// 1-based line number (1 for whole-file findings such as a certificate file).
    pub line: u32,
    /// 1-based column where the match starts.
    pub column: u32,
    /// A preview of the match. For secrets this is masked (never the full value); for certificate
    /// files it is the file name, and for deep links the scheme.
    pub preview: String,
    /// Length of the matched token (0 for whole-file findings), so the UI can show how much was
    /// redacted for secrets.
    pub length: u32,
    pub confidence: Confidence,
}

/// The result of scanning a folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    /// The absolute root that was scanned (with `~` expanded).
    pub root: String,
    pub files_scanned: u32,
    pub files_skipped: u32,
    pub findings: Vec<Finding>,
    /// True if scanning stopped early at a cap (too many findings or files).
    pub truncated: bool,
}
