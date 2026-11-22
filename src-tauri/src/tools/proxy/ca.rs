//! The proxy's certificate authority: created once and kept in the app config dir, it signs a
//! certificate for every intercepted HTTPS host. The browser has to trust it (or be launched with
//! its public-key hash, see `browser.rs`).

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use base64::Engine;
use rcgen::{
    BasicConstraints, Certificate, CertificateParams, DistinguishedName, DnType,
    ExtendedKeyUsagePurpose, IsCa, KeyPair, KeyUsagePurpose, SanType, SerialNumber,
};
use time::{Duration, OffsetDateTime};
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio_rustls::rustls::{self, ServerConfig};

use crate::error::AppError;

pub const CA_CERT_FILE: &str = "proxy-ca.pem";
pub const CA_KEY_FILE: &str = "proxy-ca-key.pem";
pub const CA_COMMON_NAME: &str = "Web Debug Toolbox Proxy CA";

/// Host configs kept in memory; the cache is emptied when it grows past this.
const MAX_CACHED_HOSTS: usize = 1000;

pub struct CertAuthority {
    /// Rebuilt from the saved key with the same subject: only used as the issuer when signing.
    ca_cert: Certificate,
    ca_key: KeyPair,
    ca_der: CertificateDer<'static>,
    ca_pem: String,
    cert_path: PathBuf,
    /// One key for every host certificate (generating keys is the slow part).
    leaf_key: KeyPair,
    cache: Mutex<HashMap<String, Arc<ServerConfig>>>,
}

fn ca_params() -> CertificateParams {
    let mut params = CertificateParams::default();
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, CA_COMMON_NAME);
    dn.push(DnType::OrganizationName, "Web Debug Toolbox");
    params.distinguished_name = dn;
    params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    params
}

fn internal(context: &str) -> impl Fn(rcgen::Error) -> AppError + '_ {
    move |e| AppError::Internal(format!("{context}: {e}"))
}

fn random_serial() -> SerialNumber {
    let mut bytes = [0u8; 16];
    bytes[..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    bytes[0] &= 0x7f; // positive
    SerialNumber::from_slice(&bytes)
}

impl CertAuthority {
    /// Loads the CA from `dir`, or creates (and saves) a new one when either file is missing or
    /// unreadable.
    pub fn load_or_create(dir: &Path) -> Result<Self, AppError> {
        let cert_path = dir.join(CA_CERT_FILE);
        let key_path = dir.join(CA_KEY_FILE);
        match (
            fs::read_to_string(&cert_path),
            fs::read_to_string(&key_path),
        ) {
            (Ok(cert_pem), Ok(key_pem)) => match KeyPair::from_pem(&key_pem) {
                Ok(key) if cert_pem.contains("BEGIN CERTIFICATE") => {
                    return Self::from_parts(key, cert_pem, cert_path);
                }
                _ => eprintln!("warning: invalid proxy CA files; creating a new CA"),
            },
            (Err(e), _) | (_, Err(e)) if e.kind() != ErrorKind::NotFound => {
                eprintln!("warning: could not read the proxy CA ({e}); creating a new CA");
            }
            _ => {}
        }
        Self::create(dir)
    }

    fn create(dir: &Path) -> Result<Self, AppError> {
        let key = KeyPair::generate().map_err(internal("Could not create the CA key"))?;
        let mut params = ca_params();
        let now = OffsetDateTime::now_utc();
        params.not_before = now - Duration::days(1);
        params.not_after = now + Duration::days(3650);
        params.serial_number = Some(random_serial());
        let cert = params
            .self_signed(&key)
            .map_err(internal("Could not create the CA certificate"))?;

        fs::create_dir_all(dir)?;
        let cert_path = dir.join(CA_CERT_FILE);
        write_private(&dir.join(CA_KEY_FILE), &key.serialize_pem())?;
        fs::write(&cert_path, cert.pem())?;
        Self::from_parts(key, cert.pem(), cert_path)
    }

    fn from_parts(ca_key: KeyPair, ca_pem: String, cert_path: PathBuf) -> Result<Self, AppError> {
        let ca_der = pem_to_der(&ca_pem)?;
        let ca_cert = ca_params()
            .self_signed(&ca_key)
            .map_err(internal("Could not load the CA"))?;
        let leaf_key = KeyPair::generate().map_err(internal("Could not create the host key"))?;
        Ok(CertAuthority {
            ca_cert,
            ca_key,
            ca_der,
            ca_pem,
            cert_path,
            leaf_key,
            cache: Mutex::new(HashMap::new()),
        })
    }

    pub fn cert_path(&self) -> &Path {
        &self.cert_path
    }

    pub fn cert_pem(&self) -> &str {
        &self.ca_pem
    }

    pub fn cert_der(&self) -> &CertificateDer<'static> {
        &self.ca_der
    }

    /// base64(SHA-256(SubjectPublicKeyInfo)) of the CA, the format of Chrome's
    /// `--ignore-certificate-errors-spki-list`.
    pub fn spki_sha256_base64(&self) -> String {
        let digest = ring::digest::digest(&ring::digest::SHA256, &self.ca_key.public_key_der());
        base64::engine::general_purpose::STANDARD.encode(digest.as_ref())
    }

    /// A certificate for `host` (DNS name or IP address) signed by the CA, DER-encoded.
    pub fn host_cert(&self, host: &str) -> Result<CertificateDer<'static>, AppError> {
        let mut params = CertificateParams::default();
        let mut dn = DistinguishedName::new();
        dn.push(DnType::CommonName, host);
        params.distinguished_name = dn;
        let san =
            match host
                .trim_start_matches('[')
                .trim_end_matches(']')
                .parse::<IpAddr>()
            {
                Ok(ip) => SanType::IpAddress(ip),
                Err(_) => SanType::DnsName(host.try_into().map_err(|e| {
                    AppError::validation(format!("Invalid host name {host:?}: {e}"))
                })?),
            };
        params.subject_alt_names = vec![san];
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        params.key_usages = vec![
            KeyUsagePurpose::DigitalSignature,
            KeyUsagePurpose::KeyEncipherment,
        ];
        params.use_authority_key_identifier_extension = true;
        let now = OffsetDateTime::now_utc();
        params.not_before = now - Duration::days(1);
        params.not_after = now + Duration::days(365);
        params.serial_number = Some(random_serial());
        let cert = params
            .signed_by(&self.leaf_key, &self.ca_cert, &self.ca_key)
            .map_err(internal("Could not sign the host certificate"))?;
        Ok(cert.der().clone())
    }

    /// TLS server config presenting a certificate for `host` (cached per host). HTTP/1.1 only.
    pub fn server_config(&self, host: &str) -> Result<Arc<ServerConfig>, AppError> {
        let host = host.to_ascii_lowercase();
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cfg) = cache.get(&host) {
            return Ok(Arc::clone(cfg));
        }
        let leaf = self.host_cert(&host)?;
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.leaf_key.serialize_der()));
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut cfg = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .and_then(|b| {
                b.with_no_client_auth()
                    .with_single_cert(vec![leaf, self.ca_der.clone()], key)
            })
            .map_err(|e| AppError::Internal(format!("TLS setup failed for {host}: {e}")))?;
        cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
        let cfg = Arc::new(cfg);
        if cache.len() >= MAX_CACHED_HOSTS {
            cache.clear();
        }
        cache.insert(host, Arc::clone(&cfg));
        Ok(cfg)
    }
}

fn pem_to_der(pem: &str) -> Result<CertificateDer<'static>, AppError> {
    let b64: String = pem
        .lines()
        .skip_while(|l| !l.starts_with("-----BEGIN CERTIFICATE"))
        .skip(1)
        .take_while(|l| !l.starts_with("-----END"))
        .collect();
    base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map(CertificateDer::from)
        .map_err(|e| AppError::Internal(format!("Invalid CA certificate file: {e}")))
}

/// Writes a file readable only by the user (the CA private key).
fn write_private(path: &Path, contents: &str) -> Result<(), AppError> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(contents.as_bytes())?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        fs::write(path, contents)?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "ca_tests.rs"]
mod tests;
