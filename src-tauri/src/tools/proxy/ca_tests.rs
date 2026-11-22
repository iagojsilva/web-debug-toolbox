use super::*;

#[test]
fn creates_then_reloads_the_same_ca() {
    let dir = tempfile::tempdir().unwrap();
    let a = CertAuthority::load_or_create(dir.path()).unwrap();
    assert!(a.cert_path().exists());
    assert!(dir.path().join(CA_KEY_FILE).exists());
    assert!(a.cert_pem().starts_with("-----BEGIN CERTIFICATE-----"));

    let b = CertAuthority::load_or_create(dir.path()).unwrap();
    assert_eq!(a.cert_pem(), b.cert_pem());
    assert_eq!(a.spki_sha256_base64(), b.spki_sha256_base64());
    assert_eq!(a.cert_der(), b.cert_der());
}

#[cfg(unix)]
#[test]
fn the_key_is_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    CertAuthority::load_or_create(dir.path()).unwrap();
    let mode = fs::metadata(dir.path().join(CA_KEY_FILE))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn invalid_files_are_replaced_by_a_new_ca() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(CA_CERT_FILE), "junk").unwrap();
    fs::write(dir.path().join(CA_KEY_FILE), "junk").unwrap();
    let ca = CertAuthority::load_or_create(dir.path()).unwrap();
    assert!(fs::read_to_string(dir.path().join(CA_CERT_FILE))
        .unwrap()
        .contains("BEGIN CERTIFICATE"));
    assert_eq!(fs::read_to_string(ca.cert_path()).unwrap(), ca.cert_pem());
}

#[test]
fn spki_hash_is_a_base64_sha256() {
    let dir = tempfile::tempdir().unwrap();
    let ca = CertAuthority::load_or_create(dir.path()).unwrap();
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(ca.spki_sha256_base64())
        .unwrap();
    assert_eq!(decoded.len(), 32);
}

#[test]
fn signs_certificates_for_names_and_ips() {
    let dir = tempfile::tempdir().unwrap();
    let ca = CertAuthority::load_or_create(dir.path()).unwrap();
    assert!(!ca.host_cert("example.com").unwrap().is_empty());
    assert!(!ca.host_cert("127.0.0.1").unwrap().is_empty());
    assert!(!ca.host_cert("[::1]").unwrap().is_empty());
    assert!(ca.host_cert("bücher.de").is_err()); // browsers send punycode
}

#[test]
fn server_configs_are_cached_per_host() {
    let dir = tempfile::tempdir().unwrap();
    let ca = CertAuthority::load_or_create(dir.path()).unwrap();
    let a = ca.server_config("Example.com").unwrap();
    let b = ca.server_config("example.com").unwrap();
    assert!(Arc::ptr_eq(&a, &b));
    assert_eq!(a.alpn_protocols, vec![b"http/1.1".to_vec()]);
    assert!(!Arc::ptr_eq(&a, &ca.server_config("other.com").unwrap()));
}

#[test]
#[ignore = "needs openssl; run manually"]
fn spki_hash_matches_openssl() {
    let dir = tempfile::tempdir().unwrap();
    let ca = CertAuthority::load_or_create(dir.path()).unwrap();
    let out = std::process::Command::new("sh")
        .arg("-c")
        .arg(format!(
            "openssl x509 -in {} -pubkey -noout | openssl pkey -pubin -outform der | openssl dgst -sha256 -binary | base64",
            ca.cert_path().display()
        ))
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(out.stdout).unwrap().trim(),
        ca.spki_sha256_base64()
    );
}
