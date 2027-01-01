// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! TLS between parts (`ARC-084`, `SCR-041`): version 1.3 only, a certificate on both sides that
//! lives at most an hour, no resumed session. Where certificates come from stands behind
//! [`CertificateSource`]; it is asked at every handshake, so that an exchange needs no pause.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use kit_ids::Instant;
use kit_request::{
    Certificate, Home, LONGEST_CERTIFICATE, Part, admit, admit_follower, admit_teller,
};
use rustls::client::ResolvesClientCert;
use rustls::client::Resumption;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls13_signature};
use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use rustls::version::TLS13;
use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, DistinguishedName, Error, ServerConfig,
    SignatureScheme,
};
use webpki::{EndEntityCert, KeyUsage, anchor_from_trusted_cert};
use x509_parser::extensions::GeneralName;

/// Where the certificates of a program come from. What cannot be told is refused.
pub trait CertificateSource: std::fmt::Debug + Send + Sync + 'static {
    /// The certificate and key that the program presents now.
    fn own(&self) -> Option<Arc<CertifiedKey>>;
    /// The authority of the cell now.
    fn authority(&self) -> Option<CertificateDer<'static>>;
    /// Whether this certificate of another program was withdrawn.
    fn withdrawn(&self, certificate: &CertificateDer<'_>) -> bool;
}

fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::aws_lc_rs::default_provider())
}

/// The certificate and key of one text in PEM, if they belong together.
#[must_use]
pub fn identity(pem: &[u8]) -> Option<Arc<CertifiedKey>> {
    let chain: Vec<_> = CertificateDer::pem_slice_iter(pem)
        .collect::<Result<_, _>>()
        .ok()?;
    let key = PrivateKeyDer::from_pem_slice(pem).ok()?;
    let certified = CertifiedKey::from_der(chain, key, &provider()).ok()?;
    certified.keys_match().ok()?;
    Some(Arc::new(certified))
}

/// A folder that an agent of the installation keeps current: `identity.pem` (certificate and
/// key, exchanged by renaming one file), `authority.pem`, and `withdrawn` with one SHA-256 in
/// hexadecimal per line.
#[derive(Debug)]
pub struct FolderSource {
    folder: PathBuf,
    last: RwLock<Option<Arc<CertifiedKey>>>,
}

impl FolderSource {
    /// The source that reads this folder.
    #[must_use]
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            last: RwLock::new(None),
        }
    }
}

impl FolderSource {
    fn read(&self, name: &str) -> Option<Arc<CertifiedKey>> {
        let read = std::fs::read(self.folder.join(name)).ok();
        match read.and_then(|pem| identity(&pem)) {
            Some(new) => {
                *self.last.write().unwrap_or_else(PoisonError::into_inner) = Some(new.clone());
                Some(new)
            }
            // A file that is being replaced by hand keeps the last one that was whole.
            None => self
                .last
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        }
    }
}

impl CertificateSource for FolderSource {
    fn own(&self) -> Option<Arc<CertifiedKey>> {
        self.read("identity.pem")
    }

    fn authority(&self) -> Option<CertificateDer<'static>> {
        CertificateDer::from_pem_file(self.folder.join("authority.pem")).ok()
    }

    fn withdrawn(&self, certificate: &CertificateDer<'_>) -> bool {
        let Ok(list) = std::fs::read_to_string(self.folder.join("withdrawn")) else {
            return true;
        };
        let hash = digest(&SHA256, certificate);
        let hex = hash.as_ref().iter().fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        });
        list.lines().any(|line| line.trim() == hex)
    }
}

/// A folder with the public certificate of a program of the edge (K-46) in `public.pem`, which
/// the program that renews it exchanges by renaming one file.
#[cfg(feature = "public")]
#[derive(Debug)]
pub struct PublicFolder(FolderSource);

#[cfg(feature = "public")]
impl PublicFolder {
    /// The source that reads this folder.
    #[must_use]
    pub fn new(folder: PathBuf) -> Self {
        Self(FolderSource::new(folder))
    }
}

#[cfg(feature = "public")]
impl crate::public::PublicCertificate for PublicFolder {
    fn now(&self) -> Option<Arc<CertifiedKey>> {
        self.0.read("public.pem")
    }
}

/// What a certificate says whose chain was checked.
#[derive(Clone, Debug)]
pub struct Verified {
    names: Vec<String>,
    not_before: Instant,
    not_after: Instant,
}

impl Certificate for Verified {
    fn names(&self) -> &[String] {
        &self.names
    }
    fn not_before(&self) -> Instant {
        self.not_before
    }
    fn not_after(&self) -> Instant {
        self.not_after
    }
}

/// The names and times of a certificate; nothing if it has a name that is not a URI.
fn read(certificate: &CertificateDer<'_>) -> Option<Verified> {
    let (rest, parsed) = x509_parser::parse_x509_certificate(certificate).ok()?;
    if !rest.is_empty() {
        return None;
    }
    let alternative = parsed.subject_alternative_name().ok()??;
    let names = alternative
        .value
        .general_names
        .iter()
        .map(|name| match name {
            GeneralName::URI(uri) => Some((*uri).to_owned()),
            _ => None,
        });
    let time = |seconds: i64| Instant::from_unix_millis(seconds.checked_mul(1000)?).ok();
    let validity = parsed.validity();
    Some(Verified {
        names: names.collect::<Option<_>>()?,
        not_before: time(validity.not_before.timestamp())?,
        not_after: time(validity.not_after.timestamp())?,
    })
}

/// From when until when a certificate counts, in milliseconds.
pub(crate) fn life(certificate: &CertificateDer<'_>) -> Option<(i64, i64)> {
    let read = read(certificate)?;
    Some((read.not_before.unix_millis(), read.not_after.unix_millis()))
}

#[derive(Clone, Copy, Debug)]
enum Side {
    Caller,
    Receiver,
}

/// Chain to the authority of the cell, valid at `now`, for this side, without an intermediate
/// (which could hide the life of the certificate).
fn chain(
    source: &dyn CertificateSource,
    certificate: &CertificateDer<'_>,
    intermediates: &[CertificateDer<'_>],
    side: Side,
    now: Instant,
) -> Option<Verified> {
    if !intermediates.is_empty() || source.withdrawn(certificate) {
        return None;
    }
    let authority = source.authority()?;
    let anchors = [anchor_from_trusted_cert(&authority).ok()?];
    let end = EndEntityCert::try_from(certificate).ok()?;
    let usage = match side {
        Side::Caller => KeyUsage::client_auth(),
        Side::Receiver => KeyUsage::server_auth(),
    };
    let seconds = u64::try_from(now.unix_millis()).ok()?.checked_div(1000)?;
    let at = UnixTime::since_unix_epoch(Duration::from_secs(seconds));
    let all = rustls::crypto::aws_lc_rs::default_provider().signature_verification_algorithms;
    end.verify_for_usage(all.all, &anchors, &[], at, usage, None, None)
        .ok()?;
    read(certificate)
}

/// The caller of a connection, if its certificate and its part may call `home` now.
#[must_use]
pub fn caller(
    source: &dyn CertificateSource,
    certificate: &CertificateDer<'_>,
    intermediates: &[CertificateDer<'_>],
    home: Home,
    now: Instant,
) -> Option<(kit_request::Peer, Instant)> {
    let verified = chain(source, certificate, intermediates, Side::Caller, now)?;
    let peer = admit(&verified, home, now);
    let peer = peer
        .or_else(|_| admit_follower(&verified, home, now))
        .or_else(|_| admit_teller(&verified, home, now))
        .ok()?;
    Some((peer, verified.not_after))
}

/// Whether the certificate is that of the program `part` of this cell, now.
fn receiver(verified: &Verified, home: Home, part: Part, now: Instant) -> bool {
    let life = verified
        .not_after
        .unix_millis()
        .checked_sub(verified.not_before.unix_millis());
    let longest = i64::try_from(LONGEST_CERTIFICATE.as_millis()).unwrap_or(0);
    life.is_some_and(|life| life > 0 && life <= longest)
        && now >= verified.not_before
        && now < verified.not_after
        && verified.names == [home.identity(part)]
}

/// Gives the time; the kit clock in a program.
pub type Time = Arc<dyn kit_ids::Clock>;

struct Check {
    source: Arc<dyn CertificateSource>,
    home: Home,
    /// The program that is called; nothing on the receiving side.
    called: Option<Part>,
    time: Time,
}

impl std::fmt::Debug for Check {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Check({})", self.home.part.name())
    }
}

fn refused() -> Error {
    Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure)
}

fn tls12() -> Error {
    Error::General("TLS 1.3 only".to_owned())
}

fn signature(
    message: &[u8],
    certificate: &CertificateDer<'_>,
    signed: &DigitallySignedStruct,
) -> Result<HandshakeSignatureValid, Error> {
    let all = rustls::crypto::aws_lc_rs::default_provider().signature_verification_algorithms;
    verify_tls13_signature(message, certificate, signed, &all)
}

fn schemes() -> Vec<SignatureScheme> {
    let provider = rustls::crypto::aws_lc_rs::default_provider();
    provider
        .signature_verification_algorithms
        .supported_schemes()
}

impl ServerCertVerifier for Check {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let now = self.time.now();
        let source = self.source.as_ref();
        let verified = chain(source, end_entity, intermediates, Side::Receiver, now);
        match (verified, self.called) {
            (Some(verified), Some(part)) if receiver(&verified, self.home, part, now) => {
                Ok(ServerCertVerified::assertion())
            }
            _ => Err(refused()),
        }
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(tls12())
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

impl ClientCertVerifier for Check {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        let source = self.source.as_ref();
        let now = self.time.now();
        caller(source, end_entity, intermediates, self.home, now)
            .map(|_| ClientCertVerified::assertion())
            .ok_or_else(refused)
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(tls12())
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

#[derive(Debug)]
struct Present(Arc<dyn CertificateSource>);

impl ResolvesServerCert for Present {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        self.0.own()
    }
}

impl ResolvesClientCert for Present {
    fn resolve(&self, _: &[&[u8]], _: &[SignatureScheme]) -> Option<Arc<CertifiedKey>> {
        self.0.own()
    }
    fn has_certs(&self) -> bool {
        true
    }
}

/// The configuration of the accepting side of `home`.
///
/// # Errors
/// If the library has no TLS 1.3.
pub fn server(
    source: Arc<dyn CertificateSource>,
    home: Home,
    time: Time,
) -> Result<ServerConfig, Error> {
    let check = Arc::new(Check {
        source: source.clone(),
        home,
        called: None,
        time,
    });
    let mut config = ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&TLS13])?
        .with_client_cert_verifier(check)
        .with_cert_resolver(Arc::new(Present(source)));
    config.send_tls13_tickets = 0;
    Ok(config)
}

/// The configuration with which `home` calls the program `part` of its cell.
///
/// # Errors
/// If the library has no TLS 1.3.
pub fn client(
    source: Arc<dyn CertificateSource>,
    home: Home,
    part: Part,
    time: Time,
) -> Result<ClientConfig, Error> {
    let check = Arc::new(Check {
        source: source.clone(),
        home,
        called: Some(part),
        time,
    });
    let mut config = ClientConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&TLS13])?
        .dangerous()
        .with_custom_certificate_verifier(check)
        .with_client_cert_resolver(Arc::new(Present(source)));
    config.resumption = Resumption::disabled();
    Ok(config)
}
