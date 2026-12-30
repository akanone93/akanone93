// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A part is what its certificate names (`ARC-084`). The files are read for every handshake, so
//! that a new certificate is taken without a start; the list of withdrawn ones fails closed.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, aws_lc_rs, verify_tls13_signature};
use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, DistinguishedName, Error, ServerConfig,
    SignatureScheme, version::TLS13,
};

/// The longest life of the certificate of a program, in seconds.
const LONGEST: i64 = 3600;

/// The folder with `identity.pem` (own certificate and key, private), `authority.pem` and
/// `withdrawn` (hashes of certificates that count no more).
#[derive(Debug, Clone)]
pub struct Files {
    folder: PathBuf,
}

/// What a checked certificate of the other side says.
#[derive(Debug, Clone)]
pub(crate) struct Peer {
    pub(crate) name: String,
    /// Seconds since 1970 from which it is not valid.
    pub(crate) until: i64,
}

/// The first and last second of the life of a certificate, seconds since 1970. `webpki` checks the
/// period before all else, so the two extreme times make it name both ends. Any other answer
/// gives nothing.
fn lifetime(certificate: &webpki::EndEntityCert<'_>) -> Option<(i64, i64)> {
    let at = |seconds| {
        let time = UnixTime::since_unix_epoch(Duration::from_secs(seconds));
        let usage = webpki::KeyUsage::client_auth();
        certificate
            .verify_for_usage(&[], &[], &[], time, usage, None, None)
            .err()
    };
    let Some(webpki::Error::CertNotValidYet { not_before, .. }) = at(0) else {
        return None;
    };
    let Some(webpki::Error::CertExpired { not_after, .. }) = at(u64::MAX) else {
        return None;
    };
    let from = i64::try_from(not_before.as_secs()).ok()?;
    let until = i64::try_from(not_after.as_secs()).ok()?;
    Some((from, until))
}

/// Whether the subject names are this URI and nothing else: `webpki` does not show IP, mail and
/// other names, and the length of the sequence leaves no room for a second one.
fn only_name(certificate: &[u8], uri: &str) -> bool {
    // A length in DER; no name is so long that it needs more than one byte of length.
    fn wrapped(tag: u8, content: &[u8]) -> Option<Vec<u8>> {
        let length = u8::try_from(content.len()).ok()?;
        let mut all = vec![tag];
        if length >= 128 {
            all.push(0x81);
        }
        all.push(length);
        all.extend_from_slice(content);
        Some(all)
    }
    let value = wrapped(0x86, uri.as_bytes())
        .and_then(|name| wrapped(0x30, &name))
        .and_then(|names| wrapped(0x04, &names));
    let Some(value) = value else {
        return false;
    };
    // The identifier of the extension, then the mark `critical` or nothing.
    let marks: [&[u8]; 2] = [&[], &[0x01, 0x01, 0xff]];
    marks.iter().any(|mark| {
        let extension = [&[0x06, 0x03, 0x55, 0x1d, 0x11], *mark, value.as_slice()].concat();
        certificate
            .windows(extension.len())
            .any(|window| window == extension)
    })
}

fn provider() -> Arc<CryptoProvider> {
    Arc::new(aws_lc_rs::default_provider())
}

impl Files {
    /// The files of this folder, if the own identity can be read now.
    ///
    /// # Errors
    /// What is wrong.
    pub fn new(folder: PathBuf) -> Result<Self, String> {
        let files = Self { folder };
        files.own().ok_or("identity.pem cannot be used")?;
        Ok(files)
    }

    fn own(&self) -> Option<Arc<CertifiedKey>> {
        let pem = crate::private(&self.folder.join("identity.pem")).ok()?;
        let chain = CertificateDer::pem_slice_iter(&pem);
        let chain: Vec<_> = chain.collect::<Result<_, _>>().ok()?;
        let key = PrivateKeyDer::from_pem_slice(&pem).ok()?;
        let certified = CertifiedKey::from_der(chain, key, &provider()).ok()?;
        certified.keys_match().ok()?;
        Some(Arc::new(certified))
    }

    /// The part that a certificate names, if it is of the authority, for this use, valid now,
    /// lives an hour at most, is not withdrawn and has exactly one name.
    pub(crate) fn peer(
        &self,
        certificate: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        usage: webpki::KeyUsage,
        now: UnixTime,
    ) -> Option<Peer> {
        let list = std::fs::read_to_string(self.folder.join("withdrawn")).ok()?;
        let hash = proofs::Hash::of(certificate);
        let mut hex = String::new();
        for byte in hash.as_bytes() {
            write!(hex, "{byte:02x}").ok()?;
        }
        if !intermediates.is_empty() || list.lines().any(|line| line.trim() == hex) {
            return None;
        }
        let authority = CertificateDer::from_pem_file(self.folder.join("authority.pem")).ok()?;
        let anchors = [webpki::anchor_from_trusted_cert(&authority).ok()?];
        let algorithms = provider().signature_verification_algorithms.all;
        let end = webpki::EndEntityCert::try_from(certificate).ok()?;
        end.verify_for_usage(algorithms, &anchors, &[], now, usage, None, None)
            .ok()?;
        let mut names = end.valid_uri_names();
        let (Some(name), None, None) = (names.next(), names.next(), end.valid_dns_names().next())
        else {
            return None;
        };
        let (from, until) = lifetime(&end)?;
        let life = until.checked_sub(from)?;
        ((1..=LONGEST).contains(&life) && only_name(certificate, name)).then(|| Peer {
            name: name.to_owned(),
            until,
        })
    }

    pub(crate) fn server(&self, admits: Admits) -> Result<ServerConfig, Error> {
        let check = Arc::new(Check {
            files: self.clone(),
            admits,
        });
        let mut config = ServerConfig::builder_with_provider(provider())
            .with_protocol_versions(&[&TLS13])?
            .with_client_cert_verifier(check.clone())
            .with_cert_resolver(check);
        config.send_tls13_tickets = 0;
        Ok(config)
    }

    pub(crate) fn client(&self, called: String) -> Result<ClientConfig, Error> {
        let own = self.own().ok_or_else(refused)?;
        let check = Arc::new(Check {
            files: self.clone(),
            admits: Arc::new(move |name| name == called),
        });
        let mut config = ClientConfig::builder_with_provider(provider())
            .with_protocol_versions(&[&TLS13])?
            .dangerous()
            .with_custom_certificate_verifier(check)
            .with_client_cert_resolver(Arc::new(Own(own)));
        config.resumption = rustls::client::Resumption::disabled();
        Ok(config)
    }
}

/// Says whether a name may connect at all.
pub(crate) type Admits = Arc<dyn Fn(&str) -> bool + Send + Sync>;

#[derive(Debug)]
struct Own(Arc<CertifiedKey>);

impl rustls::client::ResolvesClientCert for Own {
    fn resolve(&self, _: &[&[u8]], _: &[SignatureScheme]) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }
    fn has_certs(&self) -> bool {
        true
    }
}

struct Check {
    files: Files,
    admits: Admits,
}

impl std::fmt::Debug for Check {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Check")
    }
}

fn refused() -> Error {
    Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure)
}

fn signature(
    message: &[u8],
    certificate: &CertificateDer<'_>,
    signed: &DigitallySignedStruct,
) -> Result<HandshakeSignatureValid, Error> {
    let all = provider().signature_verification_algorithms;
    verify_tls13_signature(message, certificate, signed, &all)
}

fn schemes() -> Vec<SignatureScheme> {
    provider()
        .signature_verification_algorithms
        .supported_schemes()
}

impl ResolvesServerCert for Check {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        self.files.own()
    }
}

impl ClientCertVerifier for Check {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        let usage = webpki::KeyUsage::client_auth();
        let peer = self.files.peer(end, intermediates, usage, now);
        peer.filter(|peer| (self.admits)(&peer.name))
            .map(|_| ClientCertVerified::assertion())
            .ok_or_else(refused)
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(refused())
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        signature(message, certificate, signed)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        schemes()
    }
}

impl ServerCertVerifier for Check {
    fn verify_server_cert(
        &self,
        end: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let usage = webpki::KeyUsage::server_auth();
        let peer = self.files.peer(end, intermediates, usage, now);
        peer.filter(|peer| (self.admits)(&peer.name))
            .map(|_| ServerCertVerified::assertion())
            .ok_or_else(refused)
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(refused())
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        signature(message, certificate, signed)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        schemes()
    }
}

/// The longest a connection is kept, so that a withdrawal takes effect.
pub(crate) const MOST_AGE: Duration = Duration::from_secs(300);
