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
use super::models::{
    AdbDevice, AndroidPackage, DecompileRequest, DecompileResult, Decompiler, PullResult,
    PulledFile, ToolPaths,
};

const QUICK: Duration = Duration::from_secs(30);
const SHELL: Duration = Duration::from_secs(90);
const PULL: Duration = Duration::from_secs(20 * 60);
const DECOMPILE: Duration = Duration::from_secs(60 * 60);
/// Characters of program output kept for the log.
const LOG_MAX: usize = 20_000;

/// Sub-folders of an app's folder.
pub const APK_SUBDIR: &str = "apk";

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
            let mut a = args(["d", "-f", "-o"]);
            a.push(output_dir.into());
            a.push(base.into());
            if let Some(apktool) = env.find(locate::APKTOOL) {
                return Ok((apktool, a));
            }
            let jar = req.apktool_jar.as_deref().map(str::trim).filter(|j| !j.is_empty());
            match jar {
                Some(jar) => {
                    let jar = locate::expand_home(jar, env.home.as_deref());
                    if !jar.is_file() {
                        return Err(AppError::validation(format!("{} does not exist", jar.display())));
                    }
                    let java = env.java().ok_or_else(|| {
                        AppError::Io("java was not found (needed to run apktool.jar). Run `pnpm third-party` or install a JDK.".into())
                    })?;
                    let mut ja = vec![OsString::from("-jar"), jar.into_os_string()];
                    ja.extend(a);
                    Ok((java, ja))
                }
                None => Err(AppError::Io(
                    "apktool was not found. Run `pnpm third-party` in the repository to download it, install it, \
                     or set the path to apktool.jar."
                        .into(),
                )),
            }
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
