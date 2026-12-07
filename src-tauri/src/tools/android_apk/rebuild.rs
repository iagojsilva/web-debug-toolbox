//! Pure helpers for rebuilding a decompiled app: injecting a network security config that trusts
//! user-installed CAs (so a proxy like Burp can intercept the app's HTTPS), and reading the signer's
//! output. No processes or disk I/O here.

use crate::error::AppError;

/// The resource name of the config we add, kept distinct so it never clobbers one the app already
/// ships as `network_security_config.xml`.
pub const NSC_RES: &str = "nsc_webdebugtoolbox";

/// `res/xml/<NSC_RES>.xml`: trust the system CAs and the user-installed ones, and let user CAs
/// defeat certificate pinning (HTTP Toolkit's guide). This makes the app interceptable with a proxy.
pub fn network_security_config_xml() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <!-- Added by Web Debug Toolbox to allow intercepting this app's HTTPS with a user-installed CA. -->\n\
         <network-security-config>\n\
         \x20   <base-config cleartextTrafficPermitted=\"true\">\n\
         \x20       <trust-anchors>\n\
         \x20           <certificates src=\"system\" />\n\
         \x20           <certificates src=\"user\" overridePins=\"true\" />\n\
         \x20       </trust-anchors>\n\
         \x20   </base-config>\n\
         </network-security-config>\n"
    )
}

/// Adds `android:networkSecurityConfig="@xml/<NSC_RES>"` to the `<application>` element of a decoded
/// `AndroidManifest.xml`, replacing any existing value. Returns the new manifest, or an error if no
/// `<application` element is found.
pub fn patch_manifest(manifest: &str) -> Result<String, AppError> {
    let app = manifest
        .find("<application")
        .ok_or_else(|| AppError::Io("AndroidManifest.xml has no <application> element".into()))?;
    // End of the opening tag: the first '>' after "<application" (its attribute values are quoted
    // and cannot contain a raw '>').
    let rel_end = manifest[app..]
        .find('>')
        .ok_or_else(|| AppError::Io("AndroidManifest.xml: unterminated <application> tag".into()))?;
    let tag_end = app + rel_end;
    // Drop ">" and a self-closing "/" so we can re-add the attribute before them.
    let mut inner_end = tag_end;
    let tag = &manifest[app..tag_end];
    let attr = format!("android:networkSecurityConfig=\"@xml/{NSC_RES}\"");

    // Replace an existing networkSecurityConfig attribute if present in this tag.
    if let Some(rel) = tag.find("android:networkSecurityConfig=") {
        let start = app + rel;
        let after = &manifest[start + "android:networkSecurityConfig=".len()..];
        let quote = after.chars().next().filter(|c| *c == '"' || *c == '\'');
        if let Some(q) = quote {
            let val_start = start + "android:networkSecurityConfig=".len() + 1;
            if let Some(rel_close) = manifest[val_start..].find(q) {
                let end = val_start + rel_close + 1;
                return Ok(format!("{}{}{}", &manifest[..start], attr, &manifest[end..]));
            }
        }
    }

    let mut trimmed_tag_end = tag.trim_end().len();
    if tag[..trimmed_tag_end].ends_with('/') {
        trimmed_tag_end -= 1;
        inner_end = app + trimmed_tag_end;
        // keep the "/>" we skipped
        return Ok(format!(
            "{} {}{}",
            &manifest[..inner_end].trim_end(),
            attr,
            &manifest[inner_end..]
        ));
    }
    let _ = inner_end;
    Ok(format!(
        "{} {}{}",
        &manifest[..tag_end].trim_end(),
        attr,
        &manifest[tag_end..]
    ))
}

/// uber-apk-signer names its output `<stem>-aligned-debugSigned.apk` (older builds dropped the
/// `-aligned`). The stem of a signed APK file name, or `None` if it isn't one.
pub fn signed_stem(name: &str) -> Option<&str> {
    name.strip_suffix("-aligned-debugSigned.apk")
        .or_else(|| name.strip_suffix("-debugSigned.apk"))
}

/// Splits the signed APK file names into the base (`base.apk` → `base-…debugSigned.apk`) and the
/// splits, so a split app can be installed with install-multiple. Names are sorted.
pub fn classify_signed(names: &[String]) -> (Option<String>, Vec<String>) {
    let mut base = None;
    let mut splits = Vec::new();
    for n in names {
        match signed_stem(n) {
            Some("base") => base = Some(n.clone()),
            Some(_) => splits.push(n.clone()),
            None => {}
        }
    }
    splits.sort();
    (base, splits)
}

/// INSTALL_FAILED_UPDATE_INCOMPATIBLE / signature-mismatch: the device already has the app signed
/// with a different key, so the re-signed build cannot replace it without uninstalling first.
pub fn is_signature_conflict(adb_output: &str) -> bool {
    let o = adb_output;
    o.contains("INSTALL_FAILED_UPDATE_INCOMPATIBLE")
        || o.contains("signatures do not match")
        || o.contains("INCONSISTENT_CERTIFICATES")
        || o.contains("INSTALL_FAILED_VERSION_DOWNGRADE")
}

/// INSTALL_FAILED_MISSING_SPLIT: a split app was installed without all its splits. Should not
/// happen now that install uses install-multiple, but kept for a clear message if it does.
pub fn is_missing_split(adb_output: &str) -> bool {
    adb_output.contains("INSTALL_FAILED_MISSING_SPLIT")
}

/// `adb install` prints "Success" on success and otherwise a `Failure [REASON]` or `Error:` line.
pub fn install_succeeded(adb_output: &str) -> bool {
    let o = adb_output;
    o.lines().any(|l| l.trim() == "Success") && !o.contains("Failure")
}

#[cfg(test)]
#[path = "rebuild_tests.rs"]
mod tests;
