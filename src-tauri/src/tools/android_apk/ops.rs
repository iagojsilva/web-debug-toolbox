//! What the commands do: runs adb, apktool, jadx and VS Code. No Tauri types, so tests can call
//! these with a folder of fake programs.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::{Duration, Instant};

use tokio::process::Command;

use crate::error::AppError;
use crate::tools::proxy::browser;

use super::adb;
use super::locate;
use super::rebuild;
use super::models::{
    AdbDevice, AndroidPackage, DecompileRequest, DecompileResult, Decompiler, DecompiledApp,
    InstallRequest, PullResult, PulledFile, RebuildRequest, RebuildResult, ToolPaths,
};

const QUICK: Duration = Duration::from_secs(30);
const SHELL: Duration = Duration::from_secs(90);
const PULL: Duration = Duration::from_secs(20 * 60);
const DECOMPILE: Duration = Duration::from_secs(60 * 60);
const REBUILD: Duration = Duration::from_secs(30 * 60);
const INSTALL: Duration = Duration::from_secs(10 * 60);
/// Characters of program output kept for the log.
const LOG_MAX: usize = 20_000;

/// Sub-folders of an app's folder.
pub const APK_SUBDIR: &str = "apk";
/// Where `apktool d` writes, and the folder rebuilt.
pub const APKTOOL_SUBDIR: &str = "apktool";
/// Where the rebuilt + signed APK is written.
pub const REBUILT_SUBDIR: &str = "rebuilt";

/// Where programs are looked up, and the home folder (for `~`).
#[derive(Debug, Clone)]
pub struct Env {
    pub dirs: Vec<PathBuf>,
    pub home: Option<PathBuf>,
}

impl Env {
    pub fn current() -> Self {
        Env {
            dirs: locate::current_dirs(),
            home: locate::home_dir(),
        }
    }

    fn find(&self, names: &[&str]) -> Option<PathBuf> {
        locate::find_in(names, &self.dirs)
    }

    /// `PATH` for the programs run, so wrapper scripts find `java` etc.
    fn path_var(&self) -> OsString {
        std::env::join_paths(&self.dirs).unwrap_or_default()
    }

    /// `java`, skipping macOS's `/usr/bin/java` stub when no JDK is installed (it only prints
    /// "Unable to locate a Java Runtime").
    fn java(&self) -> Option<PathBuf> {
        let found = self.find(locate::JAVA)?;
        if cfg!(target_os = "macos") && found == Path::new("/usr/bin/java") {
            let has_jdk = std::process::Command::new("/usr/libexec/java_home")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if !has_jdk {
                return None;
            }
        }
        Some(found)
    }

    fn adb(&self) -> Result<PathBuf, AppError> {
        self.find(locate::ADB).ok_or_else(|| {
            AppError::Io(
                "adb was not found. Run `pnpm third-party` in the repository to download it (with jadx, apktool and Java) \
                 into third_party/, or install Android platform-tools."
                    .into(),
            )
        })
    }

    pub fn tool_paths(&self) -> ToolPaths {
        let s = |p: Option<PathBuf>| p.map(|p| p.display().to_string());
        ToolPaths {
            adb: s(self.find(locate::ADB)),
            apktool: s(self.find(locate::APKTOOL)),
            jadx: s(self.find(locate::JADX)),
            java: s(self.java()),
            uber_apk_signer: s(self.find(locate::UBER_SIGNER)),
            vscode: s(self.find(locate::VSCODE)),
            default_output_dir: s(self.home.as_ref().map(|h| h.join("web-debug-toolbox/android"))),
        }
    }
}

fn display_command(program: &Path, args: &[OsString]) -> String {
    let mut parts = vec![program
        .file_name()
        .unwrap_or(program.as_os_str())
        .to_string_lossy()
        .into_owned()];
    for a in args {
        let a = a.to_string_lossy();
        if a.contains(' ') {
            parts.push(format!("\"{a}\""));
        } else {
            parts.push(a.into_owned());
        }
    }
    parts.join(" ")
}

/// ETXTBSY: a script that was just written can briefly be "busy" while another thread forks
/// (the child holds the write handle until it execs). Retrying a moment later is enough.
const TEXT_FILE_BUSY: i32 = 26;

fn is_text_file_busy(e: &std::io::Error) -> bool {
    cfg!(unix) && e.raw_os_error() == Some(TEXT_FILE_BUSY)
}

/// Runs a program to completion (killed on timeout) and returns its output.
async fn exec(env: &Env, program: &Path, args: &[OsString], timeout: Duration) -> Result<Output, AppError> {
    let mut attempt = 0;
    let child = loop {
        let spawned = Command::new(program)
            .args(args)
            .env("PATH", env.path_var())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn();
        match spawned {
            Err(e) if is_text_file_busy(&e) && attempt < 10 => {
                attempt += 1;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            other => break other,
        }
    }
    .map_err(|e| AppError::Io(format!("Could not run {}: {e}", program.display())))?;
    match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(Ok(out)) => Ok(out),
        Ok(Err(e)) => Err(AppError::Io(format!("{} failed: {e}", display_command(program, args)))),
        Err(_) => Err(AppError::Io(format!(
            "{} took longer than {} s and was stopped",
            display_command(program, args),
            timeout.as_secs()
        ))),
    }
}

fn text(out: &Output) -> String {
    let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
    let err = String::from_utf8_lossy(&out.stderr);
    if !err.trim().is_empty() {
        if !s.is_empty() && !s.ends_with('\n') {
            s.push('\n');
        }
        s.push_str(&err);
    }
    s
}

fn args<I, S>(items: I) -> Vec<OsString>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    items.into_iter().map(|s| s.as_ref().to_owned()).collect()
}

/// Runs adb; a non-zero exit becomes an error carrying adb's message.
async fn run_adb(env: &Env, a: Vec<OsString>, timeout: Duration) -> Result<String, AppError> {
    let adb_path = env.adb()?;
    let out = exec(env, &adb_path, &a, timeout).await?;
    let t = text(&out);
    if out.status.success() {
        Ok(t)
    } else {
        let msg = t.trim();
        Err(AppError::Io(if msg.is_empty() {
            format!("{} failed ({})", display_command(&adb_path, &a), out.status)
        } else {
            explain_adb_error(msg)
        }))
    }
}

/// Adds a hint to adb's usual errors.
fn explain_adb_error(msg: &str) -> String {
    let hint = if msg.contains("unauthorized") {
        " Unlock the phone and accept the \"Allow USB debugging?\" prompt, then refresh."
    } else if msg.contains("not found") && msg.contains("device") {
        " The device is no longer connected; refresh the device list."
    } else if msg.contains("offline") {
        " The device is offline: reconnect the cable or toggle USB debugging."
    } else {
        ""
    };
    format!("{msg}{hint}")
}

async fn device_shell(env: &Env, serial: &str, cmd: &[&str]) -> Result<String, AppError> {
    adb::validate_serial(serial)?;
    let mut a = args(["-s", serial, "shell"]);
    a.extend(args(cmd));
    run_adb(env, a, SHELL).await
}

pub async fn devices(env: &Env) -> Result<Vec<AdbDevice>, AppError> {
    let out = run_adb(env, args(["devices", "-l"]), QUICK).await?;
    Ok(adb::parse_devices(&out))
}

/// `adb pair host:port code` (Android 11+ wireless debugging).
pub async fn pair(env: &Env, address: &str, code: &str) -> Result<String, AppError> {
    let address = adb::validate_address(address)?;
    let code = adb::validate_pairing_code(code)?;
    let out = run_adb(env, args(["pair", &address, &code]), QUICK).await?;
    if adb::pair_succeeded(&out) {
        Ok(out.trim().to_string())
    } else {
        Err(AppError::Io(format!(
            "Pairing failed: {}. Check the IP:port and code on the \"Pair device with pairing code\" dialog (it changes every time it opens).",
            out.trim()
        )))
    }
}

/// `adb connect host:port` (the port on the Wireless debugging screen, not the pairing one).
pub async fn connect(env: &Env, address: &str) -> Result<String, AppError> {
    let address = adb::validate_address(address)?;
    let out = run_adb(env, args(["connect", &address]), QUICK).await?;
    if adb::connect_succeeded(&out) {
        Ok(out.trim().to_string())
    } else {
        Err(AppError::Io(format!("Could not connect: {}", out.trim())))
    }
}

pub async fn disconnect(env: &Env, serial: &str) -> Result<String, AppError> {
    adb::validate_serial(serial)?;
    Ok(run_adb(env, args(["disconnect", serial]), QUICK).await?.trim().to_string())
}

pub async fn packages(env: &Env, serial: &str) -> Result<Vec<AndroidPackage>, AppError> {
    let all = device_shell(env, serial, &["pm", "list", "packages", "-f"]).await?;
    let user = device_shell(env, serial, &["pm", "list", "packages", "-3"]).await?;
    Ok(adb::parse_packages(&all, &user))
}

/// Copies every APK of `package` (base + splits) to `<output_dir>/<package>/apk/`, replacing the
/// APKs pulled before.
pub async fn pull(env: &Env, serial: &str, package: &str, output_dir: &str) -> Result<PullResult, AppError> {
    adb::validate_serial(serial)?;
    adb::validate_package(package)?;
    if output_dir.trim().is_empty() {
        return Err(AppError::validation("Choose an output folder"));
    }
    let remote = adb::parse_pm_path(&device_shell(env, serial, &["pm", "path", package]).await?);
    if remote.is_empty() {
        return Err(AppError::Io(format!("{package} is not installed on this device (pm path found no APK)")));
    }
    let version_name = device_shell(env, serial, &["dumpsys", "package", package])
        .await
        .ok()
        .and_then(|d| adb::parse_version_name(&d));

    let app_dir = locate::expand_home(output_dir.trim(), env.home.as_deref()).join(package);
    let apk_dir = app_dir.join(APK_SUBDIR);
    std::fs::create_dir_all(&apk_dir)
        .map_err(|e| AppError::Io(format!("Could not create {}: {e}", apk_dir.display())))?;
    // Splits from an earlier version would get mixed in: remove the APKs pulled before.
    for entry in std::fs::read_dir(&apk_dir)?.flatten() {
        let p = entry.path();
        if p.is_file() && p.extension().is_some_and(|e| e == "apk") {
            std::fs::remove_file(&p)?;
        }
    }

    let mut files = Vec::new();
    for r in &remote {
        let local = apk_dir.join(adb::local_apk_name(r));
        run_adb(
            env,
            vec!["-s".into(), serial.into(), "pull".into(), r.into(), local.clone().into_os_string()],
            PULL,
        )
        .await?;
        let size_bytes = std::fs::metadata(&local)
            .map_err(|e| AppError::Io(format!("adb pull did not write {}: {e}", local.display())))?
            .len();
        files.push(PulledFile {
            name: adb::local_apk_name(r),
            remote_path: r.clone(),
            local_path: local.display().to_string(),
            size_bytes,
        });
    }
    Ok(PullResult {
        package: package.to_string(),
        app_dir: app_dir.display().to_string(),
        apk_dir: apk_dir.display().to_string(),
        version_name,
        files,
    })
}

/// The APKs in an app's `apk/` folder: `base.apk` first, then the rest by name.
pub fn local_apks(app_dir: &Path) -> Result<Vec<PathBuf>, AppError> {
    let dir = app_dir.join(APK_SUBDIR);
    let mut apks: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| AppError::Io(format!("No pulled APKs in {}: {e}", dir.display())))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "apk"))
        .collect();
    apks.sort_by_key(|p| {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        (name != "base.apk", name)
    });
    if apks.is_empty() {
        return Err(AppError::Io(format!("No pulled APKs in {}; pull the app first", dir.display())));
    }
    Ok(apks)
}

/// The default output folder (`~/web-debug-toolbox/android`) when none is set.
fn output_root(env: &Env, output_dir: &str) -> Result<PathBuf, AppError> {
    let dir = output_dir.trim();
    if !dir.is_empty() {
        return Ok(locate::expand_home(dir, env.home.as_deref()));
    }
    env.home
        .as_ref()
        .map(|h| h.join("web-debug-toolbox/android"))
        .ok_or_else(|| AppError::validation("No output folder set and no home directory was found."))
}

/// A signed base APK already sits in `<app_dir>/rebuilt`.
fn rebuilt_base_exists(app_dir: &Path) -> bool {
    std::fs::read_dir(app_dir.join(REBUILT_SUBDIR))
        .map(|d| {
            d.flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .any(|n| rebuild::signed_stem(&n) == Some("base"))
        })
        .unwrap_or(false)
}

/// Lists the apps already decompiled with apktool under `output_dir` (each an
/// `<output_dir>/<package>/apktool` folder with an `AndroidManifest.xml`), so they can be rebuilt
/// without pulling again. An empty `output_dir` means the default folder. Sorted by package.
pub fn decompiled(env: &Env, output_dir: &str) -> Result<Vec<DecompiledApp>, AppError> {
    let root = output_root(env, output_dir)?;
    let mut apps = Vec::new();
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Ok(apps); // folder does not exist yet: nothing decompiled
    };
    for entry in entries.flatten() {
        let app_dir = entry.path();
        let apktool_dir = app_dir.join(APKTOOL_SUBDIR);
        if !apktool_dir.join("AndroidManifest.xml").is_file() {
            continue;
        }
        let package = app_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let apks = local_apks(&app_dir).unwrap_or_default();
        let is_base = |p: &PathBuf| p.file_name().is_some_and(|n| n == "base.apk");
        let has_apks = apks.iter().any(is_base);
        let split_count = apks.iter().filter(|p| !is_base(p)).count();
        let network_config_added = std::fs::read_to_string(apktool_dir.join("AndroidManifest.xml"))
            .map(|m| m.contains(&format!("@xml/{}", rebuild::NSC_RES)))
            .unwrap_or(false);
        let rebuilt = rebuilt_base_exists(&app_dir);
        apps.push(DecompiledApp {
            package,
            app_dir: app_dir.display().to_string(),
            apktool_dir: apktool_dir.display().to_string(),
            split_count,
            has_apks,
            network_config_added,
            rebuilt,
        });
    }
    apps.sort_by(|a, b| a.package.cmp(&b.package));
    Ok(apps)
}

/// Resolves apktool to a program and the argument prefix before its subcommand: the `apktool`
/// command directly, else `java -jar apktool.jar`.
fn apktool_program(env: &Env, apktool_jar: &Option<String>) -> Result<(PathBuf, Vec<OsString>), AppError> {
    if let Some(apktool) = env.find(locate::APKTOOL) {
        return Ok((apktool, Vec::new()));
    }
    let jar = apktool_jar.as_deref().map(str::trim).filter(|j| !j.is_empty());
    match jar {
        Some(jar) => {
            let jar = locate::expand_home(jar, env.home.as_deref());
            if !jar.is_file() {
                return Err(AppError::validation(format!("{} does not exist", jar.display())));
            }
            let java = env.java().ok_or_else(|| {
                AppError::Io("java was not found (needed to run apktool.jar). Run `pnpm third-party` or install a JDK.".into())
            })?;
            Ok((java, vec![OsString::from("-jar"), jar.into_os_string()]))
        }
        None => Err(AppError::Io(
            "apktool was not found. Run `pnpm third-party` in the repository to download it, install it, \
             or set the path to apktool.jar."
                .into(),
        )),
    }
}

/// The program and arguments for a decompiler run.
pub fn decompile_command(
    env: &Env,
    req: &DecompileRequest,
    apks: &[PathBuf],
    output_dir: &Path,
) -> Result<(PathBuf, Vec<OsString>), AppError> {
    let base = apks.first().ok_or_else(|| AppError::Io("No APK to decompile".into()))?;
    match req.decompiler {
        Decompiler::Apktool => {
            let (program, mut a) = apktool_program(env, &req.apktool_jar)?;
            a.extend(args(["d", "-f", "-o"]));
            a.push(output_dir.into());
            a.push(base.into());
            Ok((program, a))
        }
        Decompiler::Jadx => {
            let jadx = env.find(locate::JADX).ok_or_else(|| {
                AppError::Io(
                    "jadx was not found. Run `pnpm third-party` in the repository to download it, or install it."
                        .into(),
                )
            })?;
            let mut a = args(["-d"]);
            a.push(output_dir.into());
            // Config splits (split_config.*) only hold resources/native libraries for one
            // screen density, ABI or language; feature splits can hold code.
            for apk in apks {
                let name = apk.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if apk == base || !name.starts_with("split_config.") {
                    a.push(apk.into());
                }
            }
            Ok((jadx, a))
        }
    }
}

fn dir_has_entries(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|mut d| d.next().is_some())
}

/// Decompiles a pulled app into `<app_dir>/apktool` or `<app_dir>/jadx`.
pub async fn decompile(env: &Env, req: &DecompileRequest) -> Result<DecompileResult, AppError> {
    let app_dir = locate::expand_home(req.app_dir.trim(), env.home.as_deref());
    let apks = local_apks(&app_dir)?;
    let output_dir = app_dir.join(match req.decompiler {
        Decompiler::Apktool => "apktool",
        Decompiler::Jadx => "jadx",
    });
    let (program, a) = decompile_command(env, req, &apks, &output_dir)?;
    // Start clean: stale files from an earlier run would mix in (jadx does not empty its output
    // folder) and would make a failed run look like it wrote something.
    if output_dir.exists() {
        std::fs::remove_dir_all(&output_dir)
            .map_err(|e| AppError::Io(format!("Could not clear {}: {e}", output_dir.display())))?;
    }
    let command = display_command(&program, &a);
    let started = Instant::now();
    let out = exec(env, &program, &a, DECOMPILE).await?;
    let log = adb::tail(&text(&out), LOG_MAX);
    let wrote = dir_has_entries(&output_dir);
    if !out.status.success() && !wrote {
        return Err(AppError::Io(format!("{command} failed ({}):\n{log}", out.status)));
    }
    Ok(DecompileResult {
        output_dir: output_dir.display().to_string(),
        command,
        log,
        with_errors: !out.status.success(),
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

fn existing_dir(env: &Env, path: &str) -> Result<PathBuf, AppError> {
    let p = locate::expand_home(path.trim(), env.home.as_deref());
    if p.is_dir() {
        Ok(p)
    } else {
        Err(AppError::validation(format!("{} is not a folder", p.display())))
    }
}

/// Opens a folder in VS Code; returns the program used.
pub fn open_vscode(env: &Env, path: &str) -> Result<String, AppError> {
    let dir = existing_dir(env, path)?;
    if let Some(code) = env.find(locate::VSCODE) {
        return browser::launch(&code, &[dir.display().to_string()]);
    }
    if cfg!(target_os = "macos") {
        if let Some(open) = env.find(&["open"]) {
            let a = ["-a".to_string(), "Visual Studio Code".to_string(), dir.display().to_string()];
            return browser::launch(&open, &a);
        }
    }
    Err(AppError::Io(
        "VS Code's `code` command was not found. In VS Code, run \"Shell Command: Install 'code' command in PATH\" \
         from the Command Palette, then try again."
            .into(),
    ))
}

/// Injects the network security config into a decoded apktool folder: writes
/// `res/xml/<NSC_RES>.xml` and points `<application android:networkSecurityConfig>` at it.
fn add_network_config(apktool_dir: &Path) -> Result<(), AppError> {
    let xml_dir = apktool_dir.join("res").join("xml");
    std::fs::create_dir_all(&xml_dir)
        .map_err(|e| AppError::Io(format!("Could not create {}: {e}", xml_dir.display())))?;
    std::fs::write(
        xml_dir.join(format!("{}.xml", rebuild::NSC_RES)),
        rebuild::network_security_config_xml(),
    )?;
    let manifest_path = apktool_dir.join("AndroidManifest.xml");
    let manifest = std::fs::read_to_string(&manifest_path).map_err(|e| {
        AppError::Io(format!("Could not read {}: {e}", manifest_path.display()))
    })?;
    std::fs::write(&manifest_path, rebuild::patch_manifest(&manifest)?)?;
    Ok(())
}

/// Rebuilds a decompiled app (`<app_dir>/apktool`) into an installable, debug-signed APK, optionally
/// injecting the network security config first. apktool builds it; uber-apk-signer zipaligns and
/// signs it with an embedded debug key.
pub async fn rebuild(env: &Env, req: &RebuildRequest) -> Result<RebuildResult, AppError> {
    let app_dir = locate::expand_home(req.app_dir.trim(), env.home.as_deref());
    let apktool_dir = app_dir.join(APKTOOL_SUBDIR);
    if !apktool_dir.join("AndroidManifest.xml").is_file() {
        return Err(AppError::validation(format!(
            "{} is not an apktool folder. Decompile with apktool first (jadx output cannot be rebuilt).",
            apktool_dir.display()
        )));
    }
    // Resolve the signer before doing any work, so a missing signer fails fast.
    let signer = env.find(locate::UBER_SIGNER).ok_or_else(|| {
        AppError::Io(
            "uber-apk-signer was not found (needed to sign the rebuilt APK). Run `pnpm third-party` in the repository."
                .into(),
        )
    })?;
    let (apktool, apktool_prefix) = apktool_program(env, &req.apktool_jar)?;

    if req.add_network_config {
        add_network_config(&apktool_dir)?;
    }

    let rebuilt_dir = app_dir.join(REBUILT_SUBDIR);
    if rebuilt_dir.exists() {
        std::fs::remove_dir_all(&rebuilt_dir)
            .map_err(|e| AppError::Io(format!("Could not clear {}: {e}", rebuilt_dir.display())))?;
    }
    std::fs::create_dir_all(&rebuilt_dir)?;
    // Put the patched base and the app's original splits in one folder, so uber-apk-signer signs
    // them all with the same debug key. A split app must be installed with its splits, and every
    // part must share one signature.
    let unsigned_dir = rebuilt_dir.join("unsigned");
    std::fs::create_dir_all(&unsigned_dir)?;
    let unsigned_base = unsigned_dir.join("base.apk");

    let mut build_args = apktool_prefix.clone();
    build_args.extend(args(["b", "-f", "-o"]));
    build_args.push(unsigned_base.clone().into_os_string());
    build_args.push(apktool_dir.clone().into_os_string());

    let started = Instant::now();
    let build_out = exec(env, &apktool, &build_args, REBUILD).await?;
    let mut log = text(&build_out);
    if !build_out.status.success() || !unsigned_base.is_file() {
        return Err(AppError::Io(format!(
            "{} failed ({}):\n{}",
            display_command(&apktool, &build_args),
            build_out.status,
            adb::tail(&log, LOG_MAX)
        )));
    }
    // Copy the pulled splits (everything but base.apk) next to the rebuilt base to be re-signed.
    let mut had_splits = false;
    if let Ok(apks) = local_apks(&app_dir) {
        for apk in &apks {
            let name = apk.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name != "base.apk" {
                std::fs::copy(apk, unsigned_dir.join(&name))
                    .map_err(|e| AppError::Io(format!("Could not copy {name}: {e}")))?;
                had_splits = true;
            }
        }
    }

    // uber-apk-signer: zipalign + sign every APK in the folder with its embedded debug key.
    let sign_args = {
        let mut a = args(["--apks"]);
        a.push(unsigned_dir.clone().into_os_string());
        a.extend(args(["--out"]));
        a.push(rebuilt_dir.clone().into_os_string());
        a.push("--allowResign".into());
        a
    };
    let sign_out = exec(env, &signer, &sign_args, REBUILD).await?;
    log.push('\n');
    log.push_str(&text(&sign_out));
    let names: Vec<String> = std::fs::read_dir(&rebuilt_dir)
        .map_err(|e| AppError::Io(format!("Could not read {}: {e}", rebuilt_dir.display())))?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    let (base, splits) = rebuild::classify_signed(&names);
    let base = base.ok_or_else(|| {
        AppError::Io(format!(
            "{} did not produce a signed APK ({}):\n{}",
            display_command(&signer, &sign_args),
            sign_out.status,
            adb::tail(&log, LOG_MAX)
        ))
    })?;
    let apk_path = rebuilt_dir.join(&base);
    let size_bytes = std::fs::metadata(&apk_path).map(|m| m.len()).unwrap_or(0);
    let _ = had_splits;
    Ok(RebuildResult {
        apk_path: apk_path.display().to_string(),
        split_apks: splits
            .iter()
            .map(|s| rebuilt_dir.join(s).display().to_string())
            .collect(),
        size_bytes,
        network_config_added: req.add_network_config,
        command: format!(
            "{}\n{}",
            display_command(&apktool, &build_args),
            display_command(&signer, &sign_args)
        ),
        log: adb::tail(&log, LOG_MAX),
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Installs a (rebuilt) APK on the device. A debug-signed rebuild cannot replace the original
/// without uninstalling it first, so `reinstall` runs `adb uninstall` before installing.
pub async fn install(env: &Env, req: &InstallRequest) -> Result<String, AppError> {
    adb::validate_serial(&req.serial)?;
    adb::validate_package(&req.package)?;
    // The base APK, then the splits: all must exist and share the base's folder.
    let mut apks = vec![locate::expand_home(req.apk_path.trim(), env.home.as_deref())];
    for s in &req.split_apks {
        apks.push(locate::expand_home(s.trim(), env.home.as_deref()));
    }
    for apk in &apks {
        if !apk.is_file() {
            return Err(AppError::validation(format!("{} does not exist", apk.display())));
        }
    }
    if req.reinstall {
        // Ignore "not installed": adb returns a message, not a non-zero exit, and we install next.
        let _ = run_adb(
            env,
            args(["-s", &req.serial, "uninstall", &req.package]),
            QUICK,
        )
        .await;
    }
    // A split app must be installed with its splits (install-multiple), or Android refuses with
    // INSTALL_FAILED_MISSING_SPLIT.
    let mut a = args(["-s", &req.serial]);
    a.extend(args([if apks.len() > 1 { "install-multiple" } else { "install" }, "-r", "-d"]));
    for apk in &apks {
        a.push(apk.clone().into_os_string());
    }
    let adb_path = env.adb()?;
    let out = exec(env, &adb_path, &a, INSTALL).await?;
    let text = text(&out);
    if out.status.success() && rebuild::install_succeeded(&text) {
        return Ok("Installed. Open the app on the device to test it.".to_string());
    }
    if rebuild::is_signature_conflict(&text) && !req.reinstall {
        return Err(AppError::Io(
            "The device already has this app signed with a different key, so the rebuilt (debug-signed) APK \
             can't replace it. Turn on \"Uninstall original first\" and install again — note that uninstalling \
             loses the app's data on the device."
                .into(),
        ));
    }
    if rebuild::is_missing_split(&text) {
        return Err(AppError::Io(
            "Android reported a missing split. Pull the app again so all its APKs are up to date, rebuild, \
             then install."
                .into(),
        ));
    }
    Err(AppError::Io(format!(
        "adb install failed:\n{}",
        adb::tail(text.trim(), LOG_MAX)
    )))
}

/// Opens a folder in the file manager.
pub fn reveal(env: &Env, path: &str) -> Result<(), AppError> {
    let dir = existing_dir(env, path)?;
    let opener = env
        .find(&["xdg-open", "open"])
        .ok_or_else(|| AppError::Io("No program to open folders (xdg-open) was found".into()))?;
    browser::launch(&opener, &[dir.display().to_string()]).map(|_| ())
}

#[cfg(test)]
#[path = "ops_tests.rs"]
mod tests;
