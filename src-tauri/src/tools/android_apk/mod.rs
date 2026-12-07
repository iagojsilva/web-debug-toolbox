//! Android APK tool: connects to a device with adb (USB or wireless pairing), lists its apps,
//! pulls an app's APKs (base + splits) to the computer, decompiles them with apktool or jadx and
//! opens the result in VS Code. The work is in `ops.rs`; these commands only wire it to Tauri.

pub mod adb;
pub mod locate;
pub mod models;
pub mod ops;
pub mod rebuild;

use crate::error::AppError;
use models::{
    AdbDevice, AndroidPackage, DecompileRequest, DecompileResult, DecompiledApp, InstallRequest,
    PullResult, RebuildRequest, RebuildResult, ToolPaths,
};
use ops::Env;

/// Where adb, apktool, jadx, java and VS Code were found.
#[tauri::command]
pub fn android_tools() -> ToolPaths {
    Env::current().tool_paths()
}

#[tauri::command]
pub async fn android_devices() -> Result<Vec<AdbDevice>, AppError> {
    ops::devices(&Env::current()).await
}

#[tauri::command]
pub async fn android_pair(address: String, code: String) -> Result<String, AppError> {
    ops::pair(&Env::current(), &address, &code).await
}

#[tauri::command]
pub async fn android_connect(address: String) -> Result<String, AppError> {
    ops::connect(&Env::current(), &address).await
}

#[tauri::command]
pub async fn android_disconnect(serial: String) -> Result<String, AppError> {
    ops::disconnect(&Env::current(), &serial).await
}

#[tauri::command]
pub async fn android_packages(serial: String) -> Result<Vec<AndroidPackage>, AppError> {
    ops::packages(&Env::current(), &serial).await
}

#[tauri::command]
pub async fn android_pull(serial: String, package: String, output_dir: String) -> Result<PullResult, AppError> {
    ops::pull(&Env::current(), &serial, &package, &output_dir).await
}

#[tauri::command]
pub async fn android_decompile(request: DecompileRequest) -> Result<DecompileResult, AppError> {
    ops::decompile(&Env::current(), &request).await
}

/// Lists the apps already decompiled with apktool under `output_dir` (empty = the default folder).
#[tauri::command]
pub fn android_decompiled(output_dir: String) -> Result<Vec<DecompiledApp>, AppError> {
    ops::decompiled(&Env::current(), &output_dir)
}

#[tauri::command]
pub async fn android_rebuild(request: RebuildRequest) -> Result<RebuildResult, AppError> {
    ops::rebuild(&Env::current(), &request).await
}

#[tauri::command]
pub async fn android_install(request: InstallRequest) -> Result<String, AppError> {
    ops::install(&Env::current(), &request).await
}

#[tauri::command]
pub fn android_open_vscode(path: String) -> Result<String, AppError> {
    ops::open_vscode(&Env::current(), &path)
}

#[tauri::command]
pub fn android_reveal(path: String) -> Result<(), AppError> {
    ops::reveal(&Env::current(), &path)
}
