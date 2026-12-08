//! Types for the Secret Scanner tool, shared with the frontend over Tauri.

use serde::Serialize;

/// How sure we are that a finding is a real secret.
///
/// - `High`: matched a known provider key format (AWS, GitHub, Stripe, a PEM private key, a JWT…).
///   Very few false positives.
/// - `Medium`: a generic high-entropy string sitting next to a secret-like keyword. Noisier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Confidence {
    High,
    Medium,
}

/// One suspected secret, located in a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    /// Human-readable rule name, e.g. "AWS Access Key ID" or "High-entropy string near \"token\"".
    pub rule: String,
    /// Path relative to the scanned root (forward slashes).
    pub file: String,
    /// 1-based line number.
    pub line: u32,
    /// 1-based column where the match starts.
    pub column: u32,
    /// A masked preview of the match (never the full secret): e.g. `AKIA…7EXAMPLE` → `AKIA…MPLE`.
    pub preview: String,
    /// Length of the matched token, so the UI can show how much was redacted.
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
