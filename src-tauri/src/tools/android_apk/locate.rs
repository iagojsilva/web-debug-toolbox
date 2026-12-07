//! Finding the external programs (adb, apktool, jadx, java, VS Code).
//!
//! An app started from the desktop (not a terminal) often gets a short `PATH`, so besides `PATH`
//! the usual install folders are searched too: the Android SDK's `platform-tools`, Homebrew, and
//! VS Code's `bin` folder. The same list becomes the `PATH` of the programs run, so `apktool`'s
//! script finds `java` the same way. The repository's own `third_party/bin` (see
//! `scripts/fetch-third-party.mjs`) comes before all of them.

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::tools::proxy::browser::is_executable;

pub const ADB: &[&str] = &["adb"];
pub const APKTOOL: &[&str] = &["apktool"];
pub const JADX: &[&str] = &["jadx"];
pub const JAVA: &[&str] = &["java"];
pub const UBER_SIGNER: &[&str] = &["uber-apk-signer"];
pub const VSCODE: &[&str] = &["code", "codium", "code-insiders"];

/// The folders searched, in order: `PATH`, then the usual install folders (duplicates removed).
pub fn search_dirs(
    path_env: Option<OsString>,
    home: Option<&Path>,
    android_home: Option<OsString>,
    android_sdk_root: Option<OsString>,
) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = path_env
        .map(|p| env::split_paths(&p).collect())
        .unwrap_or_default();
    for sdk in [android_home, android_sdk_root].into_iter().flatten() {
        if !sdk.is_empty() {
            dirs.push(PathBuf::from(sdk).join("platform-tools"));
        }
    }
    if let Some(home) = home {
        dirs.push(home.join("Android/Sdk/platform-tools")); // Android Studio on Linux
        dirs.push(home.join("Library/Android/sdk/platform-tools")); // Android Studio on macOS
        dirs.push(home.join(".local/bin"));
        dirs.push(home.join("Applications/Visual Studio Code.app/Contents/Resources/app/bin"));
    }
    for d in [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/usr/bin",
        "/bin",
        "/snap/bin",
        "/usr/share/code/bin",
        "/Applications/Visual Studio Code.app/Contents/Resources/app/bin",
    ] {
        dirs.push(PathBuf::from(d));
    }
    let mut seen = Vec::new();
    dirs.retain(|d| {
        if d.as_os_str().is_empty() || seen.contains(d) {
            false
        } else {
            seen.push(d.clone());
            true
        }
    });
    dirs
}

/// The first executable named one of `names` (in order of preference) in `dirs`.
pub fn find_in(names: &[&str], dirs: &[PathBuf]) -> Option<PathBuf> {
    names
        .iter()
        .find_map(|name| dirs.iter().map(|d| d.join(name)).find(|p| is_executable(p)))
}

/// `third_party/bin` in the repository, filled by `pnpm third-party` (scripts/fetch-third-party.mjs).
/// The app runs from its checkout (no packaging), so the path is fixed at build time.
pub fn bundled_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../third_party/bin")
}

/// The search folders for this process: the repository's `third_party/bin` first, then
/// [`search_dirs`].
pub fn current_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![bundled_dir()];
    dirs.extend(search_dirs(
        env::var_os("PATH"),
        home_dir().as_deref(),
        env::var_os("ANDROID_HOME"),
        env::var_os("ANDROID_SDK_ROOT"),
    ));
    dirs
}

pub fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

/// Replaces a leading `~` with the home folder.
pub fn expand_home(path: &str, home: Option<&Path>) -> PathBuf {
    match (path.strip_prefix('~'), home) {
        (Some(""), Some(home)) => home.to_path_buf(),
        (Some(rest), Some(home)) if rest.starts_with('/') => home.join(rest.trim_start_matches('/')),
        _ => PathBuf::from(path),
    }
}

#[cfg(test)]
#[path = "locate_tests.rs"]
mod tests;
