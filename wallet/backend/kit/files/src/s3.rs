// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The store in the S3 form, with signed requests.

use std::net::SocketAddr;
use std::sync::Arc;

use object_store::aws::{AmazonS3Builder, S3ConditionalPut};
use object_store::{ObjectStore, RetryConfig};
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject as _;

use crate::http1::Connector;
use crate::{Access, KeyFault, Limits};

/// How the store is reached.
#[derive(Debug)]
pub enum Transport {
    /// https, trusting the certificates of this PEM text and no others.
    Tls(Vec<u8>),
    /// Plain http to this machine, for a test.
    #[cfg(feature = "testing")]
    Loopback,
}

/// Where the files lie and who asks.
#[derive(Debug)]
pub struct S3 {
    /// The store, as numbers with a port; no names are looked up.
    pub address: SocketAddr,
    /// The bucket.
    pub bucket: String,
    /// The region that the signature names.
    pub region: String,
    /// The identity that signs.
    pub access: Access,
    /// How it is reached.
    pub transport: Transport,
}

fn trusting(pem: &[u8]) -> Result<rustls::ClientConfig, KeyFault> {
    let mut roots = rustls::RootCertStore::empty();
    for certificate in CertificateDer::pem_slice_iter(pem) {
        let certificate = certificate.map_err(|_| KeyFault)?;
        roots.add(certificate).map_err(|_| KeyFault)?;
    }
    if roots.is_empty() {
        return Err(KeyFault);
    }
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| KeyFault)?;
    Ok(config.with_root_certificates(roots).with_no_client_auth())
}

impl S3 {
    /// The store behind these settings. It does not ask the network.
    ///
    /// # Errors
    /// Certificates that cannot be read, or a setting that the library refuses.
    pub fn store(self, limits: Limits) -> Result<Arc<dyn ObjectStore>, KeyFault> {
        let (scheme, tls) = match self.transport {
            Transport::Tls(pem) => ("https", Some(trusting(&pem)?)),
            #[cfg(feature = "testing")]
            Transport::Loopback if self.address.ip().is_loopback() => ("http", None),
            #[cfg(feature = "testing")]
            Transport::Loopback => return Err(KeyFault),
        };
        let retry = RetryConfig {
            max_retries: limits.retries,
            retry_timeout: limits.deadline,
            ..RetryConfig::default()
        };
        let store = AmazonS3Builder::new()
            .with_endpoint(format!("{scheme}://{}", self.address))
            .with_allow_http(tls.is_none())
            .with_bucket_name(self.bucket)
            .with_region(self.region)
            .with_access_key_id(self.access.id.as_str())
            .with_secret_access_key(self.access.secret.as_str())
            .with_conditional_put(S3ConditionalPut::ETagMatch)
            // One request for one file; not every store of this form has the other one.
            .with_disable_bulk_delete(true)
            .with_retry(retry)
            .with_http_connector(Connector::new(self.address, tls))
            .build();
        Ok(Arc::new(store.map_err(|_| KeyFault)?))
    }
}
