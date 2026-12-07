//! Unit tests for `ops.rs`, with fake `adb`, `jadx` and `apktool` scripts in a temp folder.
//!
//! Project rule: tests live in their own `<file>_tests.rs` file, never inline. See CLAUDE.md.
#![cfg(unix)]

use super::*;

const FAKE_ADB: &str = r#"#!/bin/sh
case "$*" in
  "devices -l") printf 'List of devices attached\nSER1 device usb:1 model:Pixel_7 transport_id:1\nSER2 unauthorized transport_id:2\n' ;;
  "-s SER1 shell pm list packages -f") printf 'package:/data/app/~~a==/base.apk=com.example.app\npackage:/system/app/S/S.apk=com.android.settings\n' ;;
  "-s SER1 shell pm list packages -3") echo "package:com.example.app" ;;
  "-s SER1 shell pm path com.example.app") printf 'package:/data/app/a/split_config.arm64_v8a.apk\npackage:/data/app/a/base.apk\n' ;;
  "-s SER1 shell pm path com.missing") ;;
  "-s SER1 shell dumpsys package com.example.app") echo "    versionName=1.2.3" ;;
  "-s SER1 pull "*) printf 'APK %s' "$4" > "$5" ;;
  "-s SER1 install -r -d "*) echo "Performing Streamed Install"; echo "Success" ;;
  "-s SER1 install-multiple -r -d "*) echo "Performing Streamed Install"; echo "Success" ;;
  "-s SER1 uninstall "*) echo "Success" ;;
  "-s SER2 "*) echo "error: device unauthorized." >&2; exit 1 ;;
  "connect 10.0.0.9:5555") echo "failed to connect to '10.0.0.9:5555': Connection refused" ;;
  "connect "*) echo "connected to $2" ;;
  "pair 10.0.0.9:5555 "*) echo "Failed: Wrong password or connection was dropped." ;;
  "pair "*) echo "Successfully paired to $2 [guid=adb-x]" ;;
  *) echo "unexpected: $*" >&2; exit 1 ;;
esac
"#;

/// Writes the output folder and exits 1, like jadx when some classes fail.
const FAKE_JADX: &str = r#"#!/bin/sh
/bin/mkdir -p "$2/sources"
echo "$@" > "$2/args.txt"
echo "ERROR - finished with errors, count: 3"
exit 1
"#;

/// Fails without writing anything.
const FAKE_APKTOOL_BROKEN: &str = "#!/bin/sh\necho 'Exception: brut.androlib.AndrolibException' >&2\nexit 1\n";

/// `apktool b ... -o <out> <dir>`: writes the -o target.
const FAKE_APKTOOL_BUILD: &str = r#"#!/bin/sh
out=""
prev=""
for a in "$@"; do
  if [ "$prev" = "-o" ]; then out="$a"; fi
  prev="$a"
done
echo "I: Building apk file..."
printf 'UNSIGNED' > "$out"
"#;

/// uber-apk-signer `--apks <folder> --out <dir> ...`: signs every .apk in the input folder, writing
/// <stem>-aligned-debugSigned.apk into the out dir.
const FAKE_UBER: &str = r#"#!/bin/sh
in=""
out=""
prev=""
for a in "$@"; do
  if [ "$prev" = "--apks" ]; then in="$a"; fi
  if [ "$prev" = "--out" ]; then out="$a"; fi
  prev="$a"
done
echo "Signing APKs..."
for f in "$in"/*.apk; do
  [ -e "$f" ] || continue
  b="${f##*/}"
  b="${b%.apk}"
  printf 'SIGNED' > "$out/$b-aligned-debugSigned.apk"
done
echo "- Verification: successful"
"#;

/// adb whose install always reports a signature conflict.
const FAKE_ADB_SIGCONFLICT: &str = r#"#!/bin/sh
case "$*" in
  "-s SER1 install"*) echo "Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE: Package com.example.app signatures do not match the previously installed version]" ;;
  *) echo ok ;;
esac
"#;

/// Creates an apktool-decompiled folder under <home>/out/<package> and returns its app_dir.
fn apktool_folder(f: &Fixture, package: &str) -> PathBuf {
    let app_dir = f.home.path().join("out").join(package);
    let at = app_dir.join("apktool");
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(
        at.join("AndroidManifest.xml"),
        "<manifest xmlns:android=\"x\">\n  <application android:label=\"App\">\n  </application>\n</manifest>",
    )
    .unwrap();
    app_dir
}

fn script(dir: &Path, name: &str, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

struct Fixture {
    _bin: tempfile::TempDir,
    home: tempfile::TempDir,
    env: Env,
}

fn fixture(programs: &[(&str, &str)]) -> Fixture {
    let bin = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    for (name, body) in programs {
        script(bin.path(), name, body);
    }
    let env = Env {
        dirs: vec![bin.path().to_path_buf()],
        home: Some(home.path().to_path_buf()),
    };
    Fixture { _bin: bin, home, env }
}

#[test]
fn tool_paths_report_what_was_found() {
    let f = fixture(&[("adb", FAKE_ADB)]);
    let t = f.env.tool_paths();
    assert!(t.adb.is_some_and(|p| p.ends_with("/adb")));
    assert_eq!(t.jadx, None);
    assert_eq!(t.vscode, None);
    assert!(t.default_output_dir.is_some_and(|d| d.ends_with("web-debug-toolbox/android")));
}

#[tokio::test]
async fn lists_devices_and_packages() {
    let f = fixture(&[("adb", FAKE_ADB)]);
    let d = devices(&f.env).await.unwrap();
    assert_eq!(d.len(), 2);
    assert_eq!(d[0].model.as_deref(), Some("Pixel 7"));
    let p = packages(&f.env, "SER1").await.unwrap();
    assert_eq!(p.len(), 2);
    assert_eq!(p[0].name, "com.android.settings");
    assert!(p[0].system);
    assert_eq!(p[1].path, "/data/app/~~a==/base.apk");
    assert!(!p[1].system);
}

#[tokio::test]
async fn adb_errors_carry_its_message_and_a_hint() {
    let f = fixture(&[("adb", FAKE_ADB)]);
    let e = packages(&f.env, "SER2").await.unwrap_err().to_string();
    assert!(e.contains("device unauthorized"), "{e}");
    assert!(e.contains("Allow USB debugging"), "{e}");
}

#[tokio::test]
async fn missing_adb_explains_how_to_install_it() {
    let f = fixture(&[]);
    let e = devices(&f.env).await.unwrap_err().to_string();
    assert!(e.contains("adb was not found"), "{e}");
}

#[tokio::test]
async fn pair_and_connect_check_adbs_text() {
    let f = fixture(&[("adb", FAKE_ADB)]);
    assert!(pair(&f.env, "10.0.0.5:37000", "123456").await.unwrap().contains("Successfully paired"));
    assert!(pair(&f.env, "10.0.0.9:5555", "123456").await.unwrap_err().to_string().contains("Pairing failed"));
    assert!(pair(&f.env, "10.0.0.5", "123456").await.is_err());
    assert_eq!(connect(&f.env, "10.0.0.5:41000").await.unwrap(), "connected to 10.0.0.5:41000");
    assert!(connect(&f.env, "10.0.0.9:5555").await.unwrap_err().to_string().contains("Connection refused"));
}

#[tokio::test]
async fn pulls_base_and_splits_and_replaces_old_apks() {
    let f = fixture(&[("adb", FAKE_ADB)]);
    let old = f.home.path().join("out/com.example.app/apk");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("split_config.old.apk"), "stale").unwrap();
    std::fs::write(old.join("notes.txt"), "kept").unwrap();

    let r = pull(&f.env, "SER1", "com.example.app", "~/out").await.unwrap();
    assert_eq!(r.package, "com.example.app");
    assert_eq!(r.version_name.as_deref(), Some("1.2.3"));
    assert_eq!(PathBuf::from(&r.app_dir), f.home.path().join("out/com.example.app"));
    let names: Vec<&str> = r.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["base.apk", "split_config.arm64_v8a.apk"]);
    assert_eq!(r.files[0].remote_path, "/data/app/a/base.apk");
    let content = std::fs::read_to_string(&r.files[0].local_path).unwrap();
    assert_eq!(content, "APK /data/app/a/base.apk");
    assert_eq!(r.files[0].size_bytes, content.len() as u64);
    assert!(!old.join("split_config.old.apk").exists());
    assert!(old.join("notes.txt").exists());
}

#[tokio::test]
async fn pull_rejects_bad_input_and_missing_apps() {
    let f = fixture(&[("adb", FAKE_ADB)]);
    assert!(pull(&f.env, "SER1", "com.x;reboot", "~/out").await.is_err());
    assert!(pull(&f.env, "SER1", "com.example.app", "  ").await.is_err());
    let e = pull(&f.env, "SER1", "com.missing", "~/out").await.unwrap_err().to_string();
    assert!(e.contains("not installed"), "{e}");
}

async fn pulled(f: &Fixture) -> PullResult {
    pull(&f.env, "SER1", "com.example.app", "~/out").await.unwrap()
}

#[tokio::test]
async fn jadx_gets_the_base_and_code_splits_and_partial_output_counts() {
    let f = fixture(&[("adb", FAKE_ADB), ("jadx", FAKE_JADX)]);
    let r = pulled(&f).await;
    std::fs::write(PathBuf::from(&r.apk_dir).join("split_feature.apk"), "x").unwrap();
    let req = DecompileRequest {
        app_dir: r.app_dir.clone(),
        decompiler: Decompiler::Jadx,
        apktool_jar: None,
    };
    let d = decompile(&f.env, &req).await.unwrap();
    assert_eq!(PathBuf::from(&d.output_dir), PathBuf::from(&r.app_dir).join("jadx"));
    assert!(d.with_errors);
    assert!(d.log.contains("finished with errors"));
    assert!(d.command.starts_with("jadx -d "));
    let a = std::fs::read_to_string(PathBuf::from(&d.output_dir).join("args.txt")).unwrap();
    assert!(a.contains("/apk/base.apk"));
    assert!(a.contains("/apk/split_feature.apk"));
    assert!(!a.contains("split_config"));
}

#[tokio::test]
async fn apktool_failure_without_output_is_an_error() {
    let f = fixture(&[("adb", FAKE_ADB), ("apktool", FAKE_APKTOOL_BROKEN)]);
    let r = pulled(&f).await;
    // Output left by an earlier run must not make this failure look like a partial success.
    let stale = PathBuf::from(&r.app_dir).join("apktool");
    std::fs::create_dir_all(&stale).unwrap();
    std::fs::write(stale.join("old.smali"), "x").unwrap();
    let req = DecompileRequest {
        app_dir: r.app_dir,
        decompiler: Decompiler::Apktool,
        apktool_jar: None,
    };
    let e = decompile(&f.env, &req).await.unwrap_err().to_string();
    assert!(e.contains("AndrolibException"), "{e}");
    assert!(!stale.join("old.smali").exists());
}

#[tokio::test]
async fn apktool_command_decodes_the_base_apk() {
    let f = fixture(&[("adb", FAKE_ADB), ("apktool", FAKE_APKTOOL_BROKEN)]);
    let r = pulled(&f).await;
    let apks = local_apks(Path::new(&r.app_dir)).unwrap();
    assert!(apks[0].ends_with("base.apk"));
    let req = DecompileRequest {
        app_dir: r.app_dir.clone(),
        decompiler: Decompiler::Apktool,
        apktool_jar: None,
    };
    let out = PathBuf::from(&r.app_dir).join("apktool");
    let (program, a) = decompile_command(&f.env, &req, &apks, &out).unwrap();
    assert!(program.ends_with("apktool"));
    assert_eq!(a, vec![OsString::from("d"), "-f".into(), "-o".into(), out.into(), apks[0].clone().into()]);
}

#[tokio::test]
async fn apktool_jar_runs_with_java_when_no_apktool_command() {
    let f = fixture(&[("adb", FAKE_ADB), ("java", "#!/bin/sh\nexit 0\n")]);
    let r = pulled(&f).await;
    let jar = f.home.path().join("apktool_2.12.1.jar");
    std::fs::write(&jar, "jar").unwrap();
    let apks = local_apks(Path::new(&r.app_dir)).unwrap();
    let mut req = DecompileRequest {
        app_dir: r.app_dir.clone(),
        decompiler: Decompiler::Apktool,
        apktool_jar: None,
    };
    let out = PathBuf::from(&r.app_dir).join("apktool");
    let e = decompile_command(&f.env, &req, &apks, &out).unwrap_err().to_string();
    assert!(e.contains("apktool was not found"), "{e}");

    req.apktool_jar = Some("~/apktool_2.12.1.jar".into());
    let (program, a) = decompile_command(&f.env, &req, &apks, &out).unwrap();
    assert!(program.ends_with("java"));
    assert_eq!(a[0], OsString::from("-jar"));
    assert_eq!(a[1], jar.into_os_string());
    assert_eq!(a[2], OsString::from("d"));

    req.apktool_jar = Some("~/nope.jar".into());
    assert!(decompile_command(&f.env, &req, &apks, &out).is_err());
}

#[tokio::test]
async fn decompile_needs_pulled_apks() {
    let f = fixture(&[("jadx", FAKE_JADX)]);
    let req = DecompileRequest {
        app_dir: f.home.path().join("nothing").display().to_string(),
        decompiler: Decompiler::Jadx,
        apktool_jar: None,
    };
    assert!(decompile(&f.env, &req).await.unwrap_err().to_string().contains("No pulled APKs"));
}

#[test]
fn open_vscode_needs_a_folder_and_the_code_command() {
    let f = fixture(&[]);
    assert!(open_vscode(&f.env, "~/missing").unwrap_err().to_string().contains("is not a folder"));
    if !cfg!(target_os = "macos") {
        let e = open_vscode(&f.env, "~").unwrap_err().to_string();
        assert!(e.contains("Install 'code' command in PATH"), "{e}");
    }
}

#[test]
fn open_vscode_runs_code_with_the_folder() {
    let f = fixture(&[]);
    let marker = f.home.path().join("opened.txt");
    let body = format!("#!/bin/sh\necho \"$1\" > '{}'\n", marker.display());
    script(&f.env.dirs[0], "code", &body);
    assert_eq!(open_vscode(&f.env, "~").unwrap(), "code");
    // Launched detached: wait for it to write.
    for _ in 0..50 {
        if marker.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let opened = std::fs::read_to_string(&marker).unwrap();
    assert_eq!(opened.trim(), f.home.path().display().to_string());
}

/// Adds a pulled apk/ folder (base + splits) next to the apktool folder.
fn with_pulled_splits(app_dir: &Path, splits: &[&str]) {
    let apk = app_dir.join("apk");
    std::fs::create_dir_all(&apk).unwrap();
    std::fs::write(apk.join("base.apk"), "ORIG_BASE").unwrap();
    for s in splits {
        std::fs::write(apk.join(s), "ORIG_SPLIT").unwrap();
    }
}

#[tokio::test]
async fn rebuilds_signs_base_and_splits_and_injects_the_network_config() {
    let f = fixture(&[
        ("adb", FAKE_ADB),
        ("apktool", FAKE_APKTOOL_BUILD),
        ("uber-apk-signer", FAKE_UBER),
    ]);
    let app_dir = apktool_folder(&f, "com.example.app");
    with_pulled_splits(&app_dir, &["split_config.arm64_v8a.apk", "split_config.xxhdpi.apk"]);
    let req = RebuildRequest {
        app_dir: app_dir.display().to_string(),
        add_network_config: true,
        apktool_jar: None,
    };
    let r = rebuild(&f.env, &req).await.unwrap();
    assert!(r.apk_path.ends_with("base-aligned-debugSigned.apk"));
    assert!(r.network_config_added);
    assert_eq!(std::fs::read_to_string(&r.apk_path).unwrap(), "SIGNED");

    // Both splits were re-signed into the rebuilt folder.
    let split_names: Vec<String> = r
        .split_apks
        .iter()
        .map(|p| Path::new(p).file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        split_names,
        [
            "split_config.arm64_v8a-aligned-debugSigned.apk",
            "split_config.xxhdpi-aligned-debugSigned.apk"
        ]
    );
    for p in &r.split_apks {
        assert!(Path::new(p).is_file());
    }
    assert!(r.command.contains("apktool") && r.command.contains("uber-apk-signer"));

    // Network config injected into the apktool folder.
    let at = app_dir.join("apktool");
    let nsc = at.join("res/xml").join(format!("{}.xml", super::rebuild::NSC_RES));
    assert!(nsc.is_file());
    let manifest = std::fs::read_to_string(at.join("AndroidManifest.xml")).unwrap();
    assert!(manifest.contains(&format!("@xml/{}", super::rebuild::NSC_RES)));
}

#[tokio::test]
async fn rebuilds_a_single_apk_app_with_no_splits() {
    let f = fixture(&[("apktool", FAKE_APKTOOL_BUILD), ("uber-apk-signer", FAKE_UBER)]);
    let app_dir = apktool_folder(&f, "com.single.app");
    with_pulled_splits(&app_dir, &[]); // base.apk only
    let req = RebuildRequest {
        app_dir: app_dir.display().to_string(),
        add_network_config: false,
        apktool_jar: None,
    };
    let r = rebuild(&f.env, &req).await.unwrap();
    assert!(r.apk_path.ends_with("base-aligned-debugSigned.apk"));
    assert!(r.split_apks.is_empty());
}

#[tokio::test]
async fn rebuild_without_the_network_config_leaves_the_manifest_alone() {
    let f = fixture(&[("apktool", FAKE_APKTOOL_BUILD), ("uber-apk-signer", FAKE_UBER)]);
    let app_dir = apktool_folder(&f, "com.example.app");
    let before = std::fs::read_to_string(app_dir.join("apktool/AndroidManifest.xml")).unwrap();
    let req = RebuildRequest {
        app_dir: app_dir.display().to_string(),
        add_network_config: false,
        apktool_jar: None,
    };
    let r = rebuild(&f.env, &req).await.unwrap();
    assert!(!r.network_config_added);
    let after = std::fs::read_to_string(app_dir.join("apktool/AndroidManifest.xml")).unwrap();
    assert_eq!(before, after);
    assert!(!app_dir.join("apktool/res/xml").exists());
}

#[tokio::test]
async fn rebuild_needs_an_apktool_folder_and_a_signer() {
    // jadx-only app (no apktool folder) is rejected before running anything.
    let f = fixture(&[("apktool", FAKE_APKTOOL_BUILD), ("uber-apk-signer", FAKE_UBER)]);
    let jadx_only = f.home.path().join("out/com.jadx");
    std::fs::create_dir_all(jadx_only.join("jadx/sources")).unwrap();
    let req = RebuildRequest {
        app_dir: jadx_only.display().to_string(),
        add_network_config: false,
        apktool_jar: None,
    };
    assert!(rebuild(&f.env, &req)
        .await
        .unwrap_err()
        .to_string()
        .contains("apktool folder"));

    // No signer installed.
    let f2 = fixture(&[("apktool", FAKE_APKTOOL_BUILD)]);
    let app_dir = apktool_folder(&f2, "com.example.app");
    let req = RebuildRequest {
        app_dir: app_dir.display().to_string(),
        add_network_config: false,
        apktool_jar: None,
    };
    let e = rebuild(&f2.env, &req).await.unwrap_err().to_string();
    assert!(e.contains("uber-apk-signer was not found"), "{e}");
    // It failed before building, so nothing was written.
    assert!(!app_dir.join("rebuilt").exists());
}

#[tokio::test]
async fn installs_a_rebuilt_apk_and_reinstalls_on_request() {
    let f = fixture(&[("adb", FAKE_ADB)]);
    let apk = f.home.path().join("app.apk");
    std::fs::write(&apk, "SIGNED").unwrap();
    let req = InstallRequest {
        serial: "SER1".into(),
        apk_path: apk.display().to_string(),
        split_apks: vec![],
        package: "com.example.app".into(),
        reinstall: false,
    };
    assert!(install(&f.env, &req).await.unwrap().contains("Installed"));

    let reinstall = InstallRequest { reinstall: true, ..req };
    assert!(install(&f.env, &reinstall).await.unwrap().contains("Installed"));

    // Missing file is rejected.
    let bad = InstallRequest {
        serial: "SER1".into(),
        apk_path: "~/nope.apk".into(),
        split_apks: vec![],
        package: "com.example.app".into(),
        reinstall: false,
    };
    assert!(install(&f.env, &bad).await.unwrap_err().to_string().contains("does not exist"));
}

#[tokio::test]
async fn installs_a_split_app_with_install_multiple() {
    let f = fixture(&[("adb", FAKE_ADB)]);
    let base = f.home.path().join("base.apk");
    let split = f.home.path().join("split_config.arm64_v8a.apk");
    std::fs::write(&base, "SIGNED").unwrap();
    std::fs::write(&split, "SIGNED").unwrap();
    let req = InstallRequest {
        serial: "SER1".into(),
        apk_path: base.display().to_string(),
        split_apks: vec![split.display().to_string()],
        package: "com.example.app".into(),
        reinstall: true,
    };
    assert!(install(&f.env, &req).await.unwrap().contains("Installed"));

    // A missing split is rejected before adb runs.
    let bad = InstallRequest {
        split_apks: vec!["~/missing_split.apk".into()],
        ..req
    };
    assert!(install(&f.env, &bad).await.unwrap_err().to_string().contains("does not exist"));
}

#[tokio::test]
async fn install_explains_a_signature_conflict() {
    let f = fixture(&[("adb", FAKE_ADB_SIGCONFLICT)]);
    let apk = f.home.path().join("app.apk");
    std::fs::write(&apk, "SIGNED").unwrap();
    let req = InstallRequest {
        serial: "SER1".into(),
        apk_path: apk.display().to_string(),
        split_apks: vec![],
        package: "com.example.app".into(),
        reinstall: false,
    };
    let e = install(&f.env, &req).await.unwrap_err().to_string();
    assert!(e.contains("Uninstall original first"), "{e}");
}

/// Writes `<app_dir>/apk/<name>` with some bytes.
fn write_apk(app_dir: &Path, name: &str) {
    let dir = app_dir.join("apk");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name), "APK").unwrap();
}

#[test]
fn decompiled_lists_apktool_folders_with_their_state() {
    let f = fixture(&[]);

    // A split app: base + one split pulled, no rebuild yet.
    let cinemas = apktool_folder(&f, "com.ingresso.cinemas");
    write_apk(&cinemas, "base.apk");
    write_apk(&cinemas, "split_config.arm64_v8a.apk");

    // A single-APK app, already patched with the network config and already rebuilt.
    let simple = apktool_folder(&f, "com.example.simple");
    write_apk(&simple, "base.apk");
    std::fs::write(
        simple.join("apktool/AndroidManifest.xml"),
        format!(
            "<manifest><application android:networkSecurityConfig=\"@xml/{}\"></application></manifest>",
            rebuild::NSC_RES
        ),
    )
    .unwrap();
    let rebuilt = simple.join("rebuilt");
    std::fs::create_dir_all(&rebuilt).unwrap();
    std::fs::write(rebuilt.join("base-aligned-debugSigned.apk"), "SIGNED").unwrap();

    // A jadx-only folder (no apktool manifest) is ignored.
    let jadx_only = f.home.path().join("out/com.example.jadx/jadx/sources");
    std::fs::create_dir_all(&jadx_only).unwrap();

    let apps = decompiled(&f.env, "~/out").unwrap();
    assert_eq!(apps.len(), 2);

    // Sorted by package.
    let simple_app = &apps[0];
    assert_eq!(simple_app.package, "com.example.simple");
    assert!(simple_app.has_apks);
    assert_eq!(simple_app.split_count, 0);
    assert!(simple_app.network_config_added);
    assert!(simple_app.rebuilt);
    assert!(simple_app.apktool_dir.ends_with("com.example.simple/apktool"));

    let cinemas_app = &apps[1];
    assert_eq!(cinemas_app.package, "com.ingresso.cinemas");
    assert!(cinemas_app.has_apks);
    assert_eq!(cinemas_app.split_count, 1);
    assert!(!cinemas_app.network_config_added);
    assert!(!cinemas_app.rebuilt);
}

#[test]
fn decompiled_is_empty_when_the_output_folder_is_missing() {
    let f = fixture(&[]);
    assert!(decompiled(&f.env, "~/does-not-exist").unwrap().is_empty());
    // An empty string falls back to the default folder, which also does not exist here.
    assert!(decompiled(&f.env, "").unwrap().is_empty());
}
