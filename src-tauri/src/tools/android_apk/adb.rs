//! Pure helpers around adb: input validation and parsing of its output. No processes are run here.

use crate::error::AppError;

use super::models::{AdbDevice, AndroidPackage};

/// Checks a device serial from `adb devices` (`R58M…`, `emulator-5554`, `192.168.0.5:41234`,
/// `adb-XXXX._adb-tls-connect._tcp`). It is passed as one argument, never through a shell.
pub fn validate_serial(serial: &str) -> Result<(), AppError> {
    let ok = !serial.is_empty()
        && serial.len() <= 200
        && !serial.starts_with('-')
        && serial
            .chars()
            .all(|c| c.is_ascii_graphic() && !matches!(c, '\'' | '"' | '\\' | '`' | '$'));
    if ok {
        Ok(())
    } else {
        Err(AppError::validation(format!("Invalid device serial: {serial:?}")))
    }
}

/// Checks a package name (`com.example.app`). adb runs `shell` commands through the device's
/// shell, so only Java-package characters are allowed.
pub fn validate_package(name: &str) -> Result<(), AppError> {
    let valid_segment = |s: &str| {
        s.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    if name.len() <= 255 && !name.is_empty() && name.split('.').all(valid_segment) {
        Ok(())
    } else {
        Err(AppError::validation(format!("Invalid package name: {name:?}")))
    }
}

/// Checks a `host:port` for `adb pair` / `adb connect` and returns it trimmed.
pub fn validate_address(address: &str) -> Result<String, AppError> {
    let a = address.trim();
    let err = || {
        AppError::validation(format!(
            "Enter the address as IP:port, as shown on the phone (e.g. 192.168.0.12:37123), not {address:?}"
        ))
    };
    let (host, port) = a.rsplit_once(':').ok_or_else(err)?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let port_ok = port.parse::<u16>().is_ok_and(|p| p > 0);
    let host_ok = !host.is_empty()
        && !host.starts_with('-')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '_'));
    if port_ok && host_ok {
        Ok(a.to_string())
    } else {
        Err(err())
    }
}

/// Checks the pairing code from "Pair device with pairing code" (6 digits).
pub fn validate_pairing_code(code: &str) -> Result<String, AppError> {
    let c: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    if (6..=10).contains(&c.len()) && c.chars().all(|c| c.is_ascii_digit()) {
        Ok(c)
    } else {
        Err(AppError::validation(
            "The pairing code is the 6 digits shown under \"Pair device with pairing code\"",
        ))
    }
}

/// Parses `adb devices -l`.
pub fn parse_devices(output: &str) -> Vec<AdbDevice> {
    output
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('*') && !l.starts_with("List of devices"))
        .filter_map(|line| {
            let mut tokens = line.split_whitespace();
            let serial = tokens.next()?.to_string();
            let rest: Vec<&str> = tokens.collect();
            let first = *rest.first()?;
            // "no permissions (…); see [url]" spans several tokens.
            let state = if first == "no" && rest.get(1) == Some(&"permissions") {
                "no permissions".to_string()
            } else {
                first.to_string()
            };
            let field = |key: &str| {
                rest.iter()
                    .find_map(|t| t.strip_prefix(key)?.strip_prefix(':'))
                    .filter(|v| !v.is_empty())
                    .map(str::to_string)
            };
            let wireless = serial.contains(':') || serial.contains("._adb-tls-connect.");
            Some(AdbDevice {
                model: field("model").map(|m| m.replace('_', " ")),
                product: field("product"),
                device: field("device"),
                transport_id: field("transport_id"),
                wireless,
                state,
                serial,
            })
        })
        .collect()
}

/// Parses `pm list packages -f` (`package:<path>=<name>`) and marks as system every package
/// not in `third_party` (`pm list packages -3`). Sorted by name.
pub fn parse_packages(with_paths: &str, third_party: &str) -> Vec<AndroidPackage> {
    let user: std::collections::HashSet<&str> = third_party
        .lines()
        .filter_map(|l| l.trim().strip_prefix("package:"))
        .map(str::trim)
        .collect();
    let mut out: Vec<AndroidPackage> = with_paths
        .lines()
        .filter_map(|l| l.trim().strip_prefix("package:"))
        .filter_map(|rest| {
            // The path itself can contain '=' (`/data/app/~~abc==/…`), so split on the last one.
            let (path, name) = rest.rsplit_once('=')?;
            let name = name.trim();
            if name.is_empty() || path.is_empty() {
                return None;
            }
            Some(AndroidPackage {
                system: !user.contains(name),
                name: name.to_string(),
                path: path.to_string(),
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out.dedup_by(|a, b| a.name == b.name);
    out
}

/// Parses `pm path <package>`: the base APK first, then the splits. Only absolute `.apk` paths.
pub fn parse_pm_path(output: &str) -> Vec<String> {
    let mut paths: Vec<String> = output
        .lines()
        .filter_map(|l| l.trim().strip_prefix("package:"))
        .map(str::trim)
        .filter(|p| p.starts_with('/') && p.ends_with(".apk") && !p.contains(".."))
        .map(str::to_string)
        .collect();
    // Stable: keeps the device's order for the splits.
    paths.sort_by_key(|p| !p.ends_with("/base.apk"));
    paths.dedup();
    paths
}

/// The first `versionName=` in `dumpsys package <package>`.
pub fn parse_version_name(dumpsys: &str) -> Option<String> {
    dumpsys
        .lines()
        .find_map(|l| l.trim().strip_prefix("versionName="))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// File name to save a device APK under (its last path segment), kept to safe characters.
pub fn local_apk_name(remote: &str) -> String {
    let name = remote.rsplit('/').next().unwrap_or("base.apk");
    let clean: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' })
        .collect();
    if clean.is_empty() || clean.starts_with('.') {
        format!("app{clean}")
    } else {
        clean
    }
}

/// `adb pair` exits 0 on failure too; success is told by its text.
pub fn pair_succeeded(output: &str) -> bool {
    output.contains("Successfully paired")
}

/// `adb connect` exits 0 on failure too ("failed to connect", "cannot connect").
pub fn connect_succeeded(output: &str) -> bool {
    let o = output.to_ascii_lowercase();
    (o.contains("connected to") || o.contains("already connected"))
        && !o.contains("failed")
        && !o.contains("cannot")
        && !o.contains("unable")
}

/// The last `max` characters of a log, starting at a line boundary when possible.
pub fn tail(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut start = text.len() - max;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let cut = &text[start..];
    let cut = cut.split_once('\n').map_or(cut, |(_, rest)| rest);
    format!("…\n{cut}")
}

#[cfg(test)]
#[path = "adb_tests.rs"]
mod tests;
