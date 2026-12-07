//! Unit tests for `rebuild.rs`.
//!
//! Project rule: tests live in their own `<file>_tests.rs` file, never inline. See CLAUDE.md.

use super::*;

#[test]
fn the_config_trusts_user_cas_and_overrides_pinning() {
    let xml = network_security_config_xml();
    assert!(xml.contains("<certificates src=\"user\" overridePins=\"true\" />"));
    assert!(xml.contains("<certificates src=\"system\" />"));
    assert!(xml.trim_start().starts_with("<?xml"));
}

#[test]
fn adds_the_attribute_to_a_plain_application_tag() {
    let m = "<manifest xmlns:android=\"...\">\n  <application android:label=\"App\" android:icon=\"@mipmap/ic\">\n  </application>\n</manifest>";
    let out = patch_manifest(m).unwrap();
    assert!(out.contains(&format!("android:networkSecurityConfig=\"@xml/{NSC_RES}\"")));
    assert!(out.contains("android:label=\"App\""));
    // Only the application tag changed; the rest is intact.
    assert!(out.contains("</application>"));
    assert_eq!(out.matches("networkSecurityConfig").count(), 1);
}

#[test]
fn handles_a_self_closing_application_tag() {
    let m = "<manifest>\n  <application android:name=\".App\"/>\n</manifest>";
    let out = patch_manifest(m).unwrap();
    assert!(out.contains(&format!("android:networkSecurityConfig=\"@xml/{NSC_RES}\" />")) || out.contains(&format!("android:networkSecurityConfig=\"@xml/{NSC_RES}\"/>")));
    assert!(out.contains("android:name=\".App\""));
}

#[test]
fn replaces_an_existing_network_security_config() {
    let m = "<manifest>\n  <application android:networkSecurityConfig=\"@xml/their_config\" android:label=\"A\">\n  </application>\n</manifest>";
    let out = patch_manifest(m).unwrap();
    assert!(out.contains(&format!("android:networkSecurityConfig=\"@xml/{NSC_RES}\"")));
    assert!(!out.contains("their_config"));
    assert!(out.contains("android:label=\"A\""));
    assert_eq!(out.matches("networkSecurityConfig").count(), 1);
}

#[test]
fn errors_without_an_application_element() {
    assert!(patch_manifest("<manifest></manifest>").is_err());
}

#[test]
fn classifies_the_signed_base_and_splits() {
    let names = vec![
        "base.apk".to_string(),
        "base-aligned-debugSigned.apk".to_string(),
        "base-aligned-debugSigned.apk.idsig".to_string(),
        "split_config.xxhdpi-aligned-debugSigned.apk".to_string(),
        "split_config.arm64_v8a-aligned-debugSigned.apk".to_string(),
    ];
    let (base, splits) = classify_signed(&names);
    assert_eq!(base.as_deref(), Some("base-aligned-debugSigned.apk"));
    assert_eq!(
        splits,
        [
            "split_config.arm64_v8a-aligned-debugSigned.apk",
            "split_config.xxhdpi-aligned-debugSigned.apk"
        ]
    );
}

#[test]
fn classifies_a_single_apk_app_and_older_naming() {
    let (base, splits) = classify_signed(&["base-debugSigned.apk".to_string(), "base.apk".to_string()]);
    assert_eq!(base.as_deref(), Some("base-debugSigned.apk"));
    assert!(splits.is_empty());
    assert_eq!(classify_signed(&["base.unsigned.apk".to_string()]), (None, vec![]));
    assert_eq!(signed_stem("base-aligned-debugSigned.apk"), Some("base"));
    assert_eq!(signed_stem("base.apk"), None);
}

#[test]
fn recognizes_signature_conflicts_and_success() {
    assert!(is_signature_conflict("Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE: Package ... signatures do not match]"));
    assert!(is_signature_conflict("INSTALL_FAILED_VERSION_DOWNGRADE"));
    assert!(!is_signature_conflict("Success"));
    assert!(install_succeeded("Performing Streamed Install\nSuccess\n"));
    assert!(!install_succeeded("Failure [INSTALL_FAILED_INVALID_APK]"));
    assert!(!install_succeeded("Success\nFailure [x]"));
}
