// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The connections between the servers of the platform and `api` (`PLT-080`): TLS 1.3, a
//! certificate on both sides that lives at most 24 h, and only the registered name of the other
//! side. No session is resumed, so that every connection checks the certificate.

use std::sync::Arc;
use std::time::Duration;

use rustls::client::Resumption;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{WebPkiSupportedAlgorithms, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, TrustAnchor, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::version::TLS13;
use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, DistinguishedName, Error, ServerConfig,
    SignatureScheme,
};
use webpki::{EndEntityCert, KeyUsage, anchor_from_trusted_cert};

/// The longest life of a certificate of the line.
pub const LONGEST_LIFE: Duration = Duration::from_hours(24);

/// The rule of one side of a connection.
#[derive(Clone, Debug)]
pub struct Line {
    /// The registered name of the other side, a URI. Only it is accepted.
    pub peer: String,
    /// The certificate authority of the other side.
    pub authority: CertificateDer<'static>,
    /// The longest life that is accepted; at most 24 h.
    pub longest_life: Duration,
}

/// Why a configuration is refused.
#[derive(Debug, PartialEq, Eq)]
pub enum LineFault {
    /// No name of the other side, or a longer life than 24 h.
    Rule,
    /// The authority, the own certificate or its key cannot be used.
    Certificate,
}

#[derive(Debug)]
struct Verifier {
    peer: String,
    anchor: TrustAnchor<'static>,
    longest: Duration,
    algorithms: WebPkiSupportedAlgorithms,
    hints: Vec<DistinguishedName>,
}

fn bad(cause: CertificateError) -> Error {
    Error::InvalidCertificate(cause)
}

fn after(seconds: u64) -> UnixTime {
    UnixTime::since_unix_epoch(Duration::from_secs(seconds))
}

impl Verifier {
    fn new(line: &Line) -> Result<Self, LineFault> {
        if line.peer.is_empty() || line.longest_life.is_zero() || line.longest_life > LONGEST_LIFE {
            return Err(LineFault::Rule);
        }
        let anchor = anchor_from_trusted_cert(&line.authority)
            .map_err(|_| LineFault::Certificate)?
            .to_owned();
        let provider = rustls::crypto::aws_lc_rs::default_provider();
        Ok(Self {
            peer: line.peer.clone(),
            anchor,
            longest: line.longest_life,
            algorithms: provider.signature_verification_algorithms,
            hints: Vec::new(),
        })
    }

    fn valid(
        &self,
        end: &EndEntityCert<'_>,
        usage: KeyUsage,
        at: UnixTime,
    ) -> Result<(), webpki::Error> {
        let anchors = [self.anchor.clone()];
        let all = self.algorithms.all;
        end.verify_for_usage(all, &anchors, &[], at, usage, None, None)
            .map(drop)
    }

    /// Chain and name, and a life of at most the longest one. `webpki` does not tell the times
    /// of a certificate, so its end is found by asking at instants: it must lie within the
    /// longest life from now, and one longest life before it the certificate was not yet valid.
    fn check(
        &self,
        certificate: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        usage: impl Fn() -> KeyUsage,
        now: UnixTime,
    ) -> Result<(), Error> {
        // The exchanged authority signs itself: an intermediate that ends early would hide
        // the life of the certificate.
        if !intermediates.is_empty() {
            return Err(bad(CertificateError::UnknownIssuer));
        }
        let end =
            EndEntityCert::try_from(certificate).map_err(|_| bad(CertificateError::BadEncoding))?;
        let valid = |at: u64| self.valid(&end, usage(), after(at)).is_ok();
        let now = now.as_secs();
        if !valid(now) {
            return Err(bad(CertificateError::ApplicationVerificationFailure));
        }
        let longest = self.longest.as_secs();
        let (mut last, mut beyond) = (now, now.saturating_add(longest).saturating_add(1));
        if valid(beyond) {
            return Err(bad(CertificateError::ApplicationVerificationFailure));
        }
        while beyond.saturating_sub(last) > 1 {
            let middle = last.midpoint(beyond);
            if valid(middle) {
                last = middle;
            } else {
                beyond = middle;
            }
        }
        let before = last.checked_sub(longest.saturating_add(1));
        if before.is_none_or(valid) {
            return Err(bad(CertificateError::ApplicationVerificationFailure));
        }
        let named = end.valid_uri_names().any(|n| n == self.peer);
        if named {
            Ok(())
        } else {
            Err(bad(CertificateError::NotValidForName))
        }
    }

    fn signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, certificate, signature, &self.algorithms)
    }
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        self.check(end_entity, intermediates, KeyUsage::server_auth, now)?;
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::General("TLS 1.3 only".to_owned()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.signature(message, certificate, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

impl ClientCertVerifier for Verifier {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &self.hints
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        self.check(end_entity, intermediates, KeyUsage::client_auth, now)?;
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::General("TLS 1.3 only".to_owned()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.signature(message, certificate, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::aws_lc_rs::default_provider())
}

/// The configuration of the accepting side.
///
/// # Errors
/// See [`LineFault`].
pub fn server(
    line: &Line,
    chain: Vec<CertificateDer<'static>>,
    key: PrivateKeyDer<'static>,
) -> Result<ServerConfig, LineFault> {
    let verifier = Arc::new(Verifier::new(line)?);
    let mut config = ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&TLS13])
        .map_err(|_| LineFault::Rule)?
        .with_client_cert_verifier(verifier)
        .with_single_cert(chain, key)
        .map_err(|_| LineFault::Certificate)?;
    config.send_tls13_tickets = 0;
    Ok(config)
}

/// The configuration of the calling side.
///
/// # Errors
/// See [`LineFault`].
pub fn client(
    line: &Line,
    chain: Vec<CertificateDer<'static>>,
    key: PrivateKeyDer<'static>,
) -> Result<ClientConfig, LineFault> {
    let verifier = Arc::new(Verifier::new(line)?);
    let mut config = ClientConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&TLS13])
        .map_err(|_| LineFault::Rule)?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_client_auth_cert(chain, key)
        .map_err(|_| LineFault::Certificate)?;
    config.resumption = Resumption::disabled();
    Ok(config)
}
