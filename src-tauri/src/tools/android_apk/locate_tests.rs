//! Unit tests for `locate.rs`.
//!
//! Project rule: tests live in their own `<file>_tests.rs` file, never inline. See CLAUDE.md.

use super::*;

#[cfg(unix)]
fn touch(dir: &Path, name: &str, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join(name);
    std::fs::write(&p, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn path_comes_first_then_sdk_and_usual_folders() {
    let path = env::join_paths(["/a", "/b", "/usr/bin"]).unwrap();
    let dirs = search_dirs(
        Some(path),
        Some(Path::new("/home/me")),
        Some("/sdk".into()),
        Some("".into()),
    );
    assert_eq!(dirs[0], PathBuf::from("/a"));
    assert_eq!(dirs[1], PathBuf::from("/b"));
    assert_eq!(dirs[2], PathBuf::from("/usr/bin"));
    assert_eq!(dirs[3], PathBuf::from("/sdk/platform-tools"));
    assert!(dirs.contains(&PathBuf::from("/home/me/Android/Sdk/platform-tools")));
    assert!(dirs.contains(&PathBuf::from("/home/me/Library/Android/sdk/platform-tools")));
    assert!(dirs.contains(&PathBuf::from("/opt/homebrew/bin")));
    assert!(dirs.contains(&PathBuf::from(
        "/Applications/Visual Studio Code.app/Contents/Resources/app/bin"
    )));
    // No duplicates (/usr/bin was on PATH and in the usual folders).
    assert_eq!(dirs.iter().filter(|d| d.as_path() == Path::new("/usr/bin")).count(), 1);
}

#[test]
fn works_without_path_or_home() {
    let dirs = search_dirs(None, None, None, None);
    assert!(dirs.contains(&PathBuf::from("/usr/local/bin")));
}

#[cfg(unix)]
#[test]
fn finds_executables_by_preference() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    touch(a.path(), "code", 0o644); // not executable
    touch(b.path(), "codium", 0o755);
    touch(b.path(), "code", 0o755);
    let dirs = vec![a.path().to_path_buf(), b.path().to_path_buf()];
    assert_eq!(find_in(VSCODE, &dirs), Some(b.path().join("code")));
    assert_eq!(find_in(ADB, &dirs), None);
}

#[test]
fn expands_a_leading_tilde() {
    let home = Path::new("/home/me");
    assert_eq!(expand_home("~", Some(home)), PathBuf::from("/home/me"));
    assert_eq!(expand_home("~/apks", Some(home)), PathBuf::from("/home/me/apks"));
    assert_eq!(expand_home("~other/x", Some(home)), PathBuf::from("~other/x"));
    assert_eq!(expand_home("/abs", Some(home)), PathBuf::from("/abs"));
    assert_eq!(expand_home("~/x", None), PathBuf::from("~/x"));
}

#[test]
fn the_repositorys_third_party_bin_is_searched_first() {
    let dirs = current_dirs();
    assert_eq!(dirs[0], bundled_dir());
    assert!(bundled_dir().ends_with("third_party/bin"));
}
