//! Pure secret-detection logic: no filesystem, no I/O, so it is easy to test.
//!
//! Three layers, cheapest first (see the module docs in `mod.rs`):
//!   1. Known provider key formats (prefix/charset checks) — high confidence.
//!   2. High-entropy tokens sitting next to a secret-like keyword — medium confidence.
//!   3. Filters that drop noise: skipped paths, binary files, and placeholder values.

use super::models::Confidence;

/// A match found on a single line, before it is turned into a [`super::models::Finding`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    /// 0-based byte offset of the token on the line.
    pub offset: usize,
    pub token: String,
    pub rule: String,
    pub confidence: Confidence,
}

/// Keywords that make a nearby high-entropy string suspicious (checked lowercased).
pub const KEYWORDS: &[&str] = &[
    "secret",
    "token",
    "api_key",
    "apikey",
    "api-key",
    "x-api-key",
    "access_key",
    "accesskey",
    "private_key",
    "privatekey",
    "client_secret",
    "clientsecret",
    "credential",
    "password",
    "passwd",
    "bearer",
    "auth",
];

/// Characters that can appear inside a secret token. A run of these is one token.
///
/// `=` is deliberately excluded: it only shows up as base64 *trailing* padding (which detection
/// does not need), while in `.env`-style `KEY=VALUE` lines treating it as a token char would glue
/// the key name onto the secret and hide known formats like `AKIA…`.
fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '/' | '.')
}

/// Shannon entropy (bits per symbol) over the bytes of `s`.
pub fn shannon_entropy(s: &str) -> f64 {
    if s.is_empty() {
        return 0.0;
    }
    let mut counts = [0usize; 256];
    for &b in s.as_bytes() {
        counts[b as usize] += 1;
    }
    let len = s.len() as f64;
    counts
        .iter()
        .filter(|&&c| c > 0)
        .map(|&c| {
            let p = c as f64 / len;
            -p * p.log2()
        })
        .sum()
}

/// True if `s` looks like a hex string (only hex digits).
pub fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Splits a line into `(byte_offset, token)` runs of token characters.
pub fn tokens(line: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if is_token_char(c) {
            let start = i;
            while i < bytes.len() && is_token_char(bytes[i] as char) {
                i += 1;
            }
            out.push((start, &line[start..i]));
        } else {
            i += 1;
        }
    }
    out
}

/// True if a token is obviously a placeholder / redaction / example, not a real secret.
pub fn is_placeholder(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    // Interpolation / template markers never survive extraction fully, but guard anyway.
    if token.contains(['$', '<', '>', '{', '}']) {
        return true;
    }
    const NEEDLES: &[&str] = &[
        "example",
        "changeme",
        "your-",
        "your_",
        "yourkey",
        "placeholder",
        "dummy",
        "sample",
        "redacted",
        "xxxx",
        "insert",
        "replace",
        "todo",
        "fixme",
        "notreal",
        "aaaa",
    ];
    if NEEDLES.iter().any(|n| lower.contains(n)) {
        return true;
    }
    // AWS's documented example key.
    if token == "AKIAIOSFODNN7EXAMPLE" {
        return true;
    }
    // One or two distinct characters (e.g. "00000000", "abababab", "********" won't reach here).
    let mut distinct = std::collections::BTreeSet::new();
    for ch in token.chars() {
        distinct.insert(ch);
        if distinct.len() > 2 {
            break;
        }
    }
    distinct.len() <= 2
}

/// Layer 1 — classify a token by known provider key format. Returns the rule name.
pub fn known_format(token: &str) -> Option<&'static str> {
    let is_alnum = |s: &str| s.bytes().all(|b| b.is_ascii_alphanumeric());
    let is_b64url = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    };

    // AWS access key id: AKIA/ASIA + 16 uppercase/digits, 20 total.
    if token.len() == 20
        && (token.starts_with("AKIA") || token.starts_with("ASIA"))
        && token.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        return Some("AWS Access Key ID");
    }
    // GitHub tokens.
    for p in ["ghp_", "gho_", "ghu_", "ghs_", "ghr_"] {
        if let Some(rest) = token.strip_prefix(p) {
            if rest.len() >= 36 && is_alnum(rest) {
                return Some("GitHub Token");
            }
        }
    }
    if let Some(rest) = token.strip_prefix("github_pat_") {
        if rest.len() >= 22 {
            return Some("GitHub Fine-grained Token");
        }
    }
    // Stripe secret / restricted keys (not the publishable pk_).
    if (token.starts_with("sk_live_") || token.starts_with("rk_live_")) && token.len() >= 20 {
        return Some("Stripe Secret Key");
    }
    // Slack tokens.
    for p in ["xoxb-", "xoxp-", "xoxa-", "xoxr-", "xoxs-", "xoxo-"] {
        if token.starts_with(p) && token.len() > p.len() + 8 {
            return Some("Slack Token");
        }
    }
    // Google API key: AIza + 35 of [A-Za-z0-9_-].
    if let Some(rest) = token.strip_prefix("AIza") {
        if rest.len() == 35 && is_b64url(rest) {
            return Some("Google API Key");
        }
    }
    // JSON Web Token: three base64url segments, header starts "eyJ".
    if token.starts_with("eyJ") {
        let parts: Vec<&str> = token.split('.').collect();
        if parts.len() == 3 && parts.iter().all(|p| is_b64url(p)) && token.len() > 40 {
            return Some("JSON Web Token (JWT)");
        }
    }
    None
}

/// Whether `lower_line` contains a secret-like keyword; returns the first one found.
pub fn keyword_in(lower_line: &str) -> Option<&'static str> {
    KEYWORDS.iter().copied().find(|k| lower_line.contains(k))
}

/// Layer 2 — is this token a high-entropy generic secret worth flagging in a keyword line?
fn is_high_entropy_secret(token: &str) -> bool {
    let len = token.len();
    if !(16..=200).contains(&len) {
        return false;
    }
    // Needs a digit and a letter: pure words and pure numbers are not keys.
    let has_digit = token.bytes().any(|b| b.is_ascii_digit());
    let has_alpha = token.bytes().any(|b| b.is_ascii_alphabetic());
    if !(has_digit && has_alpha) {
        return false;
    }
    let e = shannon_entropy(token);
    if is_hex(token) {
        e > 3.0
    } else {
        e > 4.5
    }
}

/// Detect all matches on one line, applying layers 1 and 2 and the placeholder filter.
pub fn detect_line(line: &str) -> Vec<Match> {
    let mut matches = Vec::new();

    // Line-level: a PEM private-key header.
    if let Some(pos) = pem_private_key_offset(line) {
        matches.push(Match {
            offset: pos,
            token: "-----BEGIN … PRIVATE KEY-----".to_string(),
            rule: "Private Key (PEM)".to_string(),
            confidence: Confidence::High,
        });
    }

    let lower = line.to_ascii_lowercase();
    let keyword = keyword_in(&lower);

    for (offset, token) in tokens(line) {
        if is_placeholder(token) {
            continue;
        }
        if let Some(rule) = known_format(token) {
            matches.push(Match {
                offset,
                token: token.to_string(),
                rule: rule.to_string(),
                confidence: Confidence::High,
            });
            continue;
        }
        if let Some(kw) = keyword {
            if is_high_entropy_secret(token) {
                matches.push(Match {
                    offset,
                    token: token.to_string(),
                    rule: format!("High-entropy string near \"{kw}\""),
                    confidence: Confidence::Medium,
                });
            }
        }
    }
    matches
}

/// Byte offset of a `-----BEGIN ... PRIVATE KEY-----` header on the line, if present.
fn pem_private_key_offset(line: &str) -> Option<usize> {
    let begin = line.find("-----BEGIN ")?;
    let rest = &line[begin..];
    if rest.contains("PRIVATE KEY-----") {
        Some(begin)
    } else {
        None
    }
}

/// A masked preview of a token — never the whole value.
pub fn mask(token: &str) -> String {
    let chars: Vec<char> = token.chars().collect();
    let n = chars.len();
    if n <= 6 {
        let head: String = chars.iter().take(1).collect();
        return format!("{head}…");
    }
    let (head_n, tail_n) = if n >= 16 { (4, 4) } else { (3, 1) };
    let head: String = chars.iter().take(head_n).collect();
    let tail: String = chars.iter().skip(n - tail_n).collect();
    format!("{head}…{tail}")
}

// ---- Layer 3: path and content filters (pure; the walker in mod.rs calls these) ----

/// Directory names that are never scanned.
const SKIP_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    ".hg",
    ".svn",
    "dist",
    "build",
    "target",
    "out",
    ".angular",
    ".next",
    ".nuxt",
    ".cache",
    "vendor",
    "__pycache__",
    "coverage",
    ".venv",
    "venv",
    "test",
    "tests",
    "__tests__",
    "__mocks__",
    "fixtures",
    "testdata",
    "e2e",
];

/// Exact filenames that are skipped (lockfiles: lots of hashes, no real secrets).
const SKIP_FILES: &[&str] = &[
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "cargo.lock",
    "composer.lock",
    "gemfile.lock",
    "poetry.lock",
    "go.sum",
    "flake.lock",
];

/// Binary / non-source extensions that are skipped by extension alone.
const BINARY_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "tif", "tiff", "pdf", "zip", "gz", "tgz",
    "bz2", "xz", "zst", "7z", "rar", "jar", "war", "apk", "aab", "dex", "so", "dll", "dylib", "a",
    "o", "class", "exe", "bin", "wasm", "woff", "woff2", "ttf", "otf", "eot", "mp3", "mp4", "mov",
    "avi", "mkv", "wav", "flac", "ogg", "webm", "psd", "ai", "mdb", "sqlite", "db",
];

fn ext_lower(name: &str) -> Option<String> {
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase())
}

/// Should this relative path (forward-slash separated) be skipped entirely?
pub fn should_skip_path(rel: &str) -> bool {
    let components: Vec<&str> = rel.split('/').filter(|c| !c.is_empty()).collect();
    let Some(name) = components.last().copied() else {
        return true;
    };
    let name_lower = name.to_ascii_lowercase();

    if components
        .iter()
        .any(|c| SKIP_DIRS.contains(&c.to_ascii_lowercase().as_str()))
    {
        return true;
    }
    if SKIP_FILES.contains(&name_lower.as_str()) {
        return true;
    }
    if name_lower.contains(".spec.") || name_lower.contains(".test.") {
        return true;
    }
    if name_lower.ends_with(".min.js") || name_lower.ends_with(".min.css") || name_lower.ends_with(".map") {
        return true;
    }
    if let Some(ext) = ext_lower(&name_lower) {
        if BINARY_EXTS.contains(&ext.as_str()) {
            return true;
        }
    }
    false
}

/// True if the first chunk of a file looks binary (contains a NUL byte).
pub fn looks_binary(head: &[u8]) -> bool {
    head.contains(&0)
}

#[cfg(test)]
#[path = "scan_tests.rs"]
mod tests;
