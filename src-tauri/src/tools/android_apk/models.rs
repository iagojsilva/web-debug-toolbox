//! Data sent between the Android APK tool's frontend and backend.

use serde::{Deserialize, Serialize};

/// Where the external programs the tool uses were found (`None` = not found).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ToolPaths {
    pub adb: Option<String>,
    pub apktool: Option<String>,
    pub jadx: Option<String>,
    pub java: Option<String>,
    /// uber-apk-signer: zipaligns and signs the rebuilt APK.
    pub uber_apk_signer: Option<String>,
    pub vscode: Option<String>,
    /// Suggested folder for pulled apps (`~/web-debug-toolbox/android`).
    pub default_output_dir: Option<String>,
}

/// One line of `adb devices -l`.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AdbDevice {
    pub serial: String,
    /// `device` when usable; also `unauthorized`, `offline`, `no permissions`, `recovery`…
    pub state: String,
    pub model: Option<String>,
    pub product: Option<String>,
    pub device: Option<String>,
    pub transport_id: Option<String>,
    /// Connected over the network (`host:port` or an mDNS `adb-…` name) rather than USB.
    pub wireless: bool,
}

/// An installed app.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AndroidPackage {
    pub name: String,
    /// Path of its base APK on the device.
    pub path: String,
    /// Not installed by the user (`pm list packages -3` does not list it).
    pub system: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PulledFile {
    pub name: String,
    pub remote_path: String,
    pub local_path: String,
    pub size_bytes: u64,
}

/// The result of pulling an app: its APKs (base + splits) copied to `<outputDir>/<package>/apk/`.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PullResult {
    pub package: String,
    /// `<outputDir>/<package>`: the folder that also gets the decompiled output.
    pub app_dir: String,
    pub apk_dir: String,
    pub version_name: Option<String>,
    pub files: Vec<PulledFile>,
}

/// An app already decompiled with apktool in the output folder (`<outputDir>/<package>/apktool`),
/// offered for rebuilding without pulling it again.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DecompiledApp {
    /// The folder name, normally the package (e.g. `com.ingresso.cinemas`).
    pub package: String,
    /// `<outputDir>/<package>`: pass as a [`RebuildRequest`]'s `app_dir`.
    pub app_dir: String,
    pub apktool_dir: String,
    /// Pulled split APKs (base excluded). Non-zero means install needs install-multiple.
    pub split_count: usize,
    /// The base APK is still present under `apk/`, so the app can be reinstalled after a rebuild.
    pub has_apks: bool,
    /// The decoded manifest already references the injected network security config.
    pub network_config_added: bool,
    /// A previously rebuilt, signed base APK is present under `rebuilt/`.
    pub rebuilt: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RebuildRequest {
    /// The `appDir` of a [`PullResult`] (its `apktool/` folder is rebuilt).
    pub app_dir: String,
    /// Inject a network security config that trusts user-installed CAs, so the app can be
    /// intercepted with a proxy like Burp.
    #[serde(default)]
    pub add_network_config: bool,
    #[serde(default)]
    pub apktool_jar: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RebuildResult {
    /// The signed base APK ready to install.
    pub apk_path: String,
    /// The app's splits, re-signed with the same debug key. A split app must be installed with
    /// these too (install-multiple), or Android refuses with INSTALL_FAILED_MISSING_SPLIT.
    pub split_apks: Vec<String>,
    pub size_bytes: u64,
    /// Whether the network security config was added.
    pub network_config_added: bool,
    /// The commands that ran, for the log.
    pub command: String,
    pub log: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallRequest {
    pub serial: String,
    pub apk_path: String,
    /// The re-signed splits (install-multiple with the base when non-empty).
    #[serde(default)]
    pub split_apks: Vec<String>,
    pub package: String,
    /// Uninstall the installed app first (needed because the rebuild is signed with a debug key, so
    /// its signature differs from the original). Loses the app's data on the device.
    #[serde(default)]
    pub reinstall: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Decompiler {
    /// Smali + decoded resources and manifest (what `apktool d` gives; can be rebuilt).
    Apktool,
    /// Java sources (easier to read).
    Jadx,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecompileRequest {
    /// The `appDir` of a [`PullResult`].
    pub app_dir: String,
    pub decompiler: Decompiler,
    /// Optional `apktool.jar` to run with `java -jar` when no `apktool` command is installed.
    #[serde(default)]
    pub apktool_jar: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DecompileResult {
    pub output_dir: String,
    /// The command that ran, for the log.
    pub command: String,
    /// The end of its output (stdout + stderr).
    pub log: String,
    /// It exited with an error but still wrote output (jadx does this when some classes fail).
    pub with_errors: bool,
    pub duration_ms: u64,
}
