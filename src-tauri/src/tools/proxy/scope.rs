//! Target scope: host patterns deciding which requests are recorded. An empty scope records
//! everything. Out-of-scope requests are still forwarded, just not reported.

use std::sync::{Arc, RwLock};

use crate::error::AppError;

/// Scope shared between the commands and the running proxy (changes apply immediately).
pub type SharedScope = Arc<RwLock<Vec<String>>>;

pub const MAX_PATTERNS: usize = 200;

/// Lower-cases a pattern and strips what is not part of a host: a scheme (`https://`), a path,
/// and a port. Patterns are host names, IPs or globs with `*` (any characters, dots included),
/// e.g. `*.example.com`.
pub fn normalize_pattern(raw: &str) -> Result<String, AppError> {
    let mut p = raw.trim().to_ascii_lowercase();
    if let Some(i) = p.find("://") {
        p = p[i + 3..].to_string();
    }
    if let Some(i) = p.find(['/', '?', '#']) {
        p.truncate(i);
    }
    if p.starts_with('[') {
        // IPv6 literal: keep the brackets, drop a port after them.
        if let Some(end) = p.find(']') {
            p.truncate(end + 1);
        }
    } else if let Some(i) = p.rfind(':') {
        p.truncate(i);
    }
    let valid = !p.is_empty()
        && p.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '*' | '[' | ']' | ':')
        });
    if !valid || p.chars().all(|c| c == '*' || c == '.') {
        return Err(AppError::validation(format!(
            "Invalid scope host {raw:?}: use a host name like example.com or a pattern like *.example.com"
        )));
    }
    Ok(p)
}

/// Normalizes and de-duplicates a scope list (order kept).
pub fn normalize_scope(raw: &[String]) -> Result<Vec<String>, AppError> {
    if raw.len() > MAX_PATTERNS {
        return Err(AppError::validation(format!(
            "At most {MAX_PATTERNS} scope hosts"
        )));
    }
    let mut out: Vec<String> = Vec::with_capacity(raw.len());
    for r in raw {
        let p = normalize_pattern(r)?;
        if !out.contains(&p) {
            out.push(p);
        }
    }
    Ok(out)
}

/// Glob match of a normalized pattern against a host (case-insensitive, no port).
pub fn host_matches(pattern: &str, host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    let (p, h) = (pattern.as_bytes(), host.as_bytes());
    // Iterative wildcard matching with backtracking to the last `*`.
    let (mut pi, mut hi) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while hi < h.len() {
        if pi < p.len() && p[pi] == b'*' {
            star = Some((pi, hi));
            pi += 1;
        } else if pi < p.len() && p[pi] == h[hi] {
            pi += 1;
            hi += 1;
        } else if let Some((sp, sh)) = star {
            pi = sp + 1;
            hi = sh + 1;
            star = Some((sp, sh + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == b'*')
}

/// Whether requests to `host` are recorded: always with an empty scope.
pub fn in_scope(scope: &[String], host: &str) -> bool {
    scope.is_empty() || scope.iter().any(|p| host_matches(p, host))
}

#[cfg(test)]
#[path = "scope_tests.rs"]
mod tests;
