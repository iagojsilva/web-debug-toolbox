//! Secret Scanner tool — walks a folder and reports suspected leaked credentials.
//!
//! It reports three categories of finding (see `scan.rs`, which is pure and tested):
//!   - **Secrets.** Known provider key formats (AWS `AKIA…`, GitHub `ghp_…`, Stripe `sk_live_…`,
//!     Slack `xox[bp]-…`, Google `AIza…`), PEM private keys and JWTs (high confidence); plus generic
//!     high-entropy tokens next to a keyword like `secret`/`token`/`api_key` (medium).
//!   - **Certificate files.** Cert bundles and keystores by extension/name (`.pem`, `.cer`, `.bks`,
//!     `.p12`, `cacert…`) or by a PEM certificate block in the content.
//!   - **Deep links.** Custom `android:scheme="…"` handlers (attack-surface inventory).
//!
//! Filters drop noise: skip `node_modules`, `.git`, build output, lockfiles, generic binaries and
//! test fixtures; ignore placeholders (`xxx`, `changeme`, `${ENV}`) and documented example keys.
//!
//! Scanning a large tree (a decompiled APK is tens of thousands of files) must not freeze the UI,
//! so the command runs off the main thread via `spawn_blocking`, and inside it the per-file work is
//! spread over `cores - 1` worker threads: the directory walk collects candidate files, then the
//! workers read and scan them in parallel.

pub mod models;
pub mod scan;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use std::collections::HashSet;

use crate::error::AppError;
use crate::tools::android_apk::locate::{expand_home, home_dir};
use models::{Category, Finding, ScanResult};

/// How much of a file to sniff for a NUL byte before deciding it is binary.
const BINARY_SNIFF: usize = 8192;
/// Files larger than this are skipped (minified bundles, data dumps…).
const MAX_FILE_SIZE: u64 = 5 * 1024 * 1024;
/// Stop after this many findings or files, and mark the result truncated.
const MAX_FINDINGS: usize = 2000;
const MAX_FILES: usize = 50_000;

/// Scan the folder `path` for secrets. `path` may start with `~`.
///
/// Async + `spawn_blocking`: the heavy walk and file reads happen on a blocking thread pool, so the
/// Tauri main thread (and the UI) stay responsive while a scan runs.
#[tauri::command]
pub async fn secret_scanner_scan(path: String) -> Result<ScanResult, AppError> {
    tokio::task::spawn_blocking(move || run_scan(&path))
        .await
        .map_err(|e| AppError::Internal(format!("scan task failed: {e}")))?
}

/// Worker threads to use: all cores but one, at least one.
fn worker_count() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .saturating_sub(1)
        .max(1)
}

/// The synchronous core: validate, walk, then scan in parallel. Called on a blocking thread.
fn run_scan(path: &str) -> Result<ScanResult, AppError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation("Choose a folder to scan."));
    }
    let root = expand_home(trimmed, home_dir().as_deref());
    let meta = fs::metadata(&root)
        .map_err(|e| AppError::validation(format!("Cannot open {}: {e}", root.display())))?;
    if !meta.is_dir() {
        return Err(AppError::validation(format!(
            "{} is not a folder.",
            root.display()
        )));
    }

    // 1. Walk the tree (cheap, single-threaded) and collect the files worth reading.
    let (files, walk_truncated) = collect_files(&root);
    let files = Arc::new(files);

    // 2. Read and scan file contents in parallel across `cores - 1` threads.
    let next = Arc::new(AtomicUsize::new(0));
    let found = Arc::new(AtomicUsize::new(0));
    let hit_findings_cap = Arc::new(AtomicBool::new(false));
    let workers = worker_count().min(files.len().max(1));

    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let files = Arc::clone(&files);
        let next = Arc::clone(&next);
        let found = Arc::clone(&found);
        let hit_findings_cap = Arc::clone(&hit_findings_cap);
        handles.push(std::thread::spawn(move || {
            let mut findings: Vec<Finding> = Vec::new();
            let mut scanned = 0u32;
            let mut skipped = 0u32;
            loop {
                if found.load(Ordering::Relaxed) >= MAX_FINDINGS {
                    hit_findings_cap.store(true, Ordering::Relaxed);
                    break;
                }
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= files.len() {
                    break;
                }
                let (path, rel) = &files[i];
                match scan_one_file(path, rel) {
                    Some(fs) => {
                        scanned += 1;
                        found.fetch_add(fs.len(), Ordering::Relaxed);
                        findings.extend(fs);
                    }
                    None => skipped += 1,
                }
            }
            (findings, scanned, skipped)
        }));
    }

    let mut result = ScanResult {
        root: root.display().to_string(),
        truncated: walk_truncated,
        ..Default::default()
    };
    for h in handles {
        let (findings, scanned, skipped) = h
            .join()
            .map_err(|_| AppError::Internal("a scan worker panicked".into()))?;
        result.findings.extend(findings);
        result.files_scanned += scanned;
        result.files_skipped += skipped;
    }
    if hit_findings_cap.load(Ordering::Relaxed) {
        result.truncated = true;
    }

    // High-confidence first, then by location, for a stable, useful order.
    result.findings.sort_by(|a, b| {
        (a.confidence as usize)
            .cmp(&(b.confidence as usize))
            .then_with(|| a.file.cmp(&b.file))
            .then_with(|| a.line.cmp(&b.line))
            .then_with(|| a.column.cmp(&b.column))
    });
    if result.findings.len() > MAX_FINDINGS {
        result.findings.truncate(MAX_FINDINGS);
        result.truncated = true;
    }
    Ok(result)
}

/// Walk the tree and collect the files to scan, applying the path filters. Does not read contents.
/// Returns the files and whether the [`MAX_FILES`] cap was hit.
fn collect_files(root: &Path) -> (Vec<(PathBuf, String)>, bool) {
    let mut files = Vec::new();
    let mut truncated = false;
    let mut stack = vec![root.to_path_buf()];
    'walk: while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue, // unreadable dir: skip quietly
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let rel = rel_path(root, &p);
            if scan::should_skip_path(&rel) {
                continue;
            }
            let ft = match entry.file_type() {
                Ok(t) => t,
                Err(_) => continue,
            };
            if ft.is_symlink() {
                continue; // don't follow symlinks (avoids cycles and escaping the root)
            }
            if ft.is_dir() {
                stack.push(p);
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            if files.len() >= MAX_FILES {
                truncated = true;
                break 'walk;
            }
            files.push((p, rel));
        }
    }
    (files, truncated)
}

/// Read one file and return its findings, or `None` if it was skipped (oversized or unreadable).
///
/// A certificate/keystore file is reported by its name even when its bytes are binary; otherwise a
/// binary file is skipped. Text files are scanned line by line for secrets and deep links, and
/// sniffed for a PEM certificate block.
fn scan_one_file(path: &Path, rel: &str) -> Option<Vec<Finding>> {
    if let Ok(meta) = path.metadata() {
        if meta.len() > MAX_FILE_SIZE {
            return None;
        }
    }
    let bytes = fs::read(path).ok()?;
    let name = rel.rsplit('/').next().unwrap_or(rel);

    let mut findings = Vec::new();

    // Certificate / keystore by file name — works for binary keystores (.bks, .p12, …) too.
    let cert_by_name = scan::classify_cert_file(name);
    if let Some((rule, confidence)) = cert_by_name {
        findings.push(cert_finding(rel, name, rule, confidence));
    }

    let head = &bytes[..bytes.len().min(BINARY_SNIFF)];
    if scan::looks_binary(head) {
        // Binary: can't scan contents. Count it as scanned only if its name already flagged it as
        // certificate material (e.g. a .bks/.p12 keystore); otherwise treat it as skipped.
        return if findings.is_empty() { None } else { Some(findings) };
    }

    let text = String::from_utf8_lossy(&bytes);

    // Certificate material by content (extensionless PEM files), unless the name already caught it.
    if cert_by_name.is_none() {
        let head_text: String = text.chars().take(BINARY_SNIFF).collect();
        if scan::pem_cert_marker(&head_text) {
            findings.push(cert_finding(rel, name, "Certificate file", models::Confidence::Low));
        }
    }

    // Per-file de-duplication of deep-link schemes (a manifest repeats them across components).
    let mut seen_schemes: HashSet<String> = HashSet::new();
    for (i, line) in text.lines().enumerate() {
        for m in scan::detect_line(line) {
            if m.category == Category::DeepLink && !seen_schemes.insert(m.token.clone()) {
                continue;
            }
            let (preview, length) = match m.category {
                Category::Secret => (scan::mask(&m.token), m.token.chars().count() as u32),
                Category::DeepLink => (m.token.clone(), 0),
                Category::Certificate => (m.token.clone(), 0),
            };
            findings.push(Finding {
                category: m.category,
                rule: m.rule,
                file: rel.to_string(),
                line: (i + 1) as u32,
                column: char_column(line, m.offset),
                preview,
                length,
                confidence: m.confidence,
            });
            if findings.len() >= MAX_FINDINGS {
                break;
            }
        }
    }
    Some(findings)
}

/// A whole-file certificate finding (line 1), previewing the file name.
fn cert_finding(rel: &str, name: &str, rule: &str, confidence: models::Confidence) -> Finding {
    Finding {
        category: Category::Certificate,
        rule: rule.to_string(),
        file: rel.to_string(),
        line: 1,
        column: 1,
        preview: name.to_string(),
        length: 0,
        confidence,
    }
}

/// Relative path from `root` to `p`, using forward slashes. Falls back to the full path.
fn rel_path(root: &Path, p: &Path) -> String {
    let rel = p.strip_prefix(root).unwrap_or(p);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// 1-based character column of a byte offset within a line.
fn char_column(line: &str, byte_offset: usize) -> u32 {
    let off = byte_offset.min(line.len());
    (line[..off].chars().count() + 1) as u32
}

// Tests live in their own file (project rule, see CLAUDE.md).
#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
