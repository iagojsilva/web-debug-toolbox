//! Unit tests for `adb.rs`.
//!
//! Project rule: tests live in their own `<file>_tests.rs` file, never inline. See CLAUDE.md.

use super::*;

#[test]
fn parses_usb_wireless_and_unusable_devices() {
    let out = "* daemon not running; starting now at tcp:5037\n\
               * daemon started successfully\n\
               List of devices attached\n\
               R58M123ABC             device usb:1-1 product:beyond1 model:SM_G973F device:beyond1 transport_id:1\n\
               192.168.0.12:41234     device product:panther model:Pixel_7 device:panther transport_id:3\n\
               adb-29b8._adb-tls-connect._tcp device product:x model:y device:z transport_id:4\n\
               emulator-5554          unauthorized transport_id:2\n\
               0123456789ABCDEF       no permissions (missing udev rules? user is in the plugdev group); see [http://developer.android.com/tools/device.html] usb:1-2 transport_id:5\n\
               \n";
    let d = parse_devices(out);
    assert_eq!(d.len(), 5);
    assert_eq!(d[0].serial, "R58M123ABC");
    assert_eq!(d[0].state, "device");
    assert_eq!(d[0].model.as_deref(), Some("SM G973F"));
    assert_eq!(d[0].product.as_deref(), Some("beyond1"));
    assert_eq!(d[0].transport_id.as_deref(), Some("1"));
    assert!(!d[0].wireless);
    assert!(d[1].wireless);
    assert_eq!(d[1].model.as_deref(), Some("Pixel 7"));
    assert!(d[2].wireless);
    assert_eq!(d[3].state, "unauthorized");
    assert_eq!(d[3].model, None);
    assert_eq!(d[4].state, "no permissions");
    assert_eq!(d[4].transport_id.as_deref(), Some("5"));
}

#[test]
fn no_devices_is_an_empty_list() {
    assert!(parse_devices("List of devices attached\n\n").is_empty());
}

#[test]
fn parses_packages_with_equals_in_paths_and_marks_system_apps() {
    let all = "package:/data/app/~~Xy3==/com.example.app-Ab==/base.apk=com.example.app\n\
               package:/system/app/Settings/Settings.apk=com.android.settings\r\n\
               package:/data/app/~~q==/br.com.bank-1/base.apk=br.com.bank\n\
               garbage line\n\
               package:/data/app/x/base.apk=br.com.bank\n";
    let user = "package:com.example.app\npackage:br.com.bank\n";
    let p = parse_packages(all, user);
    let names: Vec<&str> = p.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["br.com.bank", "com.android.settings", "com.example.app"]);
    assert_eq!(p[2].path, "/data/app/~~Xy3==/com.example.app-Ab==/base.apk");
    assert!(!p[0].system);
    assert!(p[1].system);
    assert!(!p[2].system);
}

#[test]
fn pm_path_puts_base_first_and_keeps_splits() {
    let out = "package:/data/app/x/split_config.arm64_v8a.apk\n\
               package:/data/app/x/base.apk\n\
               package:/data/app/x/split_config.pt.apk\n\
               package:/data/app/../etc/passwd.apk\n\
               package:relative.apk\n";
    assert_eq!(
        parse_pm_path(out),
        [
            "/data/app/x/base.apk",
            "/data/app/x/split_config.arm64_v8a.apk",
            "/data/app/x/split_config.pt.apk"
        ]
    );
    assert!(parse_pm_path("").is_empty());
}

#[test]
fn version_name_is_the_first_one() {
    let d = "Packages:\n  Package [com.x] (abc):\n    versionCode=42 minSdk=24\n    versionName=3.1.4\n    versionName=0.0\n";
    assert_eq!(parse_version_name(d).as_deref(), Some("3.1.4"));
    assert_eq!(parse_version_name("nothing"), None);
}

#[test]
fn package_names_are_checked_before_reaching_the_device_shell() {
    assert!(validate_package("com.example.app").is_ok());
    assert!(validate_package("br.com.app_1").is_ok());
    assert!(validate_package("android").is_ok());
    for bad in ["", "com.example;reboot", "com..x", "1com.x", "com.x$(id)", "com.x y", "-f"] {
        assert!(validate_package(bad).is_err(), "{bad}");
    }
}

#[test]
fn serials_are_checked() {
    for ok in ["R58M123ABC", "emulator-5554", "192.168.0.12:41234", "adb-29b8._adb-tls-connect._tcp"] {
        assert!(validate_serial(ok).is_ok(), "{ok}");
    }
    for bad in ["", "-s", "a b", "x'y", "x$y"] {
        assert!(validate_serial(bad).is_err(), "{bad}");
    }
}

#[test]
fn addresses_and_codes_are_checked() {
    assert_eq!(validate_address(" 192.168.0.12:37123 ").ok().as_deref(), Some("192.168.0.12:37123"));
    assert!(validate_address("[fe80::1]:5555").is_ok());
    assert!(validate_address("phone.local:5555").is_ok());
    for bad in ["192.168.0.12", "192.168.0.12:0", "192.168.0.12:99999", ":5555", "-x:1", "a b:1"] {
        assert!(validate_address(bad).is_err(), "{bad}");
    }
    assert_eq!(validate_pairing_code("123 456").ok().as_deref(), Some("123456"));
    assert!(validate_pairing_code("12345").is_err());
    assert!(validate_pairing_code("12a456").is_err());
}

#[test]
fn local_names_keep_safe_characters() {
    assert_eq!(local_apk_name("/data/app/x/base.apk"), "base.apk");
    assert_eq!(local_apk_name("/data/app/x/split_config.arm64_v8a.apk"), "split_config.arm64_v8a.apk");
    assert_eq!(local_apk_name("/data/app/x/we ird$.apk"), "we_ird_.apk");
    assert_eq!(local_apk_name("/data/app/x/.apk"), "app.apk");
}

#[test]
fn pair_and_connect_success_is_read_from_the_text() {
    assert!(pair_succeeded("Successfully paired to 192.168.0.12:37123 [guid=adb-1]"));
    assert!(!pair_succeeded("Failed: Unable to start pairing client."));
    assert!(connect_succeeded("connected to 192.168.0.12:41234"));
    assert!(connect_succeeded("already connected to 192.168.0.12:41234"));
    assert!(!connect_succeeded("failed to connect to '192.168.0.12:41234': Connection refused"));
    assert!(!connect_succeeded("cannot connect to 192.168.0.12:41234: No route to host"));
}

#[test]
fn tail_keeps_the_end_at_a_line_boundary() {
    assert_eq!(tail("short", 100), "short");
    let t = tail("line one\nline two\nline three\n", 15);
    assert_eq!(t, "…\nline three\n");
    // Multi-byte characters do not split.
    let s = "é".repeat(50);
    assert!(tail(&s, 11).ends_with('é'));
}
