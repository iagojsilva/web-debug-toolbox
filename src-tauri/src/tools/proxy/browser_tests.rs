use super::*;

#[cfg(unix)]
fn touch(dir: &Path, name: &str, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join(name);
    std::fs::write(&p, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(unix)]
#[test]
fn finds_the_first_executable_candidate_on_path() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    touch(a.path(), "chromium", 0o644); // not executable
    touch(b.path(), "chromium", 0o755);
    touch(b.path(), "brave-browser", 0o755);
    let path = env::join_paths([a.path(), b.path()]).unwrap();
    assert_eq!(find_browser(Some(path)), Some(b.path().join("chromium")));
}

#[test]
fn nothing_found_without_path_or_browsers() {
    assert_eq!(find_browser(None), None);
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(
        find_browser(Some(empty.path().as_os_str().to_owned())),
        None
    );
}

#[test]
fn args_route_everything_through_the_proxy() {
    let args = browser_args(8888, "abc=", Path::new("/tmp/profile"));
    assert!(args.contains(&"--user-data-dir=/tmp/profile".to_string()));
    assert!(args.contains(&"--proxy-server=http://127.0.0.1:8888".to_string()));
    assert!(args.contains(&"--proxy-bypass-list=<-loopback>".to_string()));
    assert!(args.contains(&"--ignore-certificate-errors-spki-list=abc=".to_string()));
    assert_eq!(args.last().map(String::as_str), Some("http://wdt.proxy/"));
}
