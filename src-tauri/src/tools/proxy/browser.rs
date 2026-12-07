//! Launching a Chromium-based browser that goes through the proxy and accepts its certificates
//! without installing the CA (a separate profile, like Burp's embedded browser).

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::error::AppError;

/// Browsers looked up on `PATH`, in order.
pub const CANDIDATES: &[&str] = &[
    "google-chrome",
    "google-chrome-stable",
    "chromium",
    "chromium-browser",
    "brave-browser",
    "microsoft-edge",
];

/// Profile directory name inside the app config dir (kept between launches).
pub const PROFILE_DIR: &str = "proxy-browser-profile";

/// The first of [`CANDIDATES`] found in `path` (a `PATH`-style list).
pub fn find_browser(path: Option<OsString>) -> Option<PathBuf> {
    let path = path?;
    CANDIDATES.iter().find_map(|name| {
        env::split_paths(&path)
            .map(|dir| dir.join(name))
            .find(|p| is_executable(p))
    })
}

pub(crate) fn is_executable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        p.is_file()
    }
}

/// Command-line flags: own profile, every request through the proxy (localhost included, which
/// Chrome bypasses by default), and the proxy CA's key accepted.
pub fn browser_args(port: u16, ca_spki_sha256: &str, profile_dir: &Path) -> Vec<String> {
    vec![
        format!("--user-data-dir={}", profile_dir.display()),
        format!("--proxy-server=http://127.0.0.1:{port}"),
        "--proxy-bypass-list=<-loopback>".into(),
        format!("--ignore-certificate-errors-spki-list={ca_spki_sha256}"),
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
        format!("http://{}/", super::server::MAGIC_HOST),
    ]
}

/// Starts the browser detached; returns its file name.
pub fn launch(binary: &Path, args: &[String]) -> Result<String, AppError> {
    let mut child = Command::new(binary)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| AppError::Io(format!("Could not start {}: {e}", binary.display())))?;
    // Reap it when it exits so it does not linger as a zombie.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(binary
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default())
}

#[cfg(test)]
#[path = "browser_tests.rs"]
mod tests;
