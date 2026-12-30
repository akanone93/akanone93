// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the seal needs from outside, and the digests over canonical bytes.

use core::future::Future;
use core::pin::Pin;
use core::time::Duration;

use aws_lc_rs::digest::{Context, SHA256};
use kit_errors::GeneralError;

use crate::Fault;

/// An answer that comes later.
pub type Pending<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The key service or the watch could not be reached, so nothing is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the service could not be reached")]
pub struct Unavailable;

impl From<Unavailable> for Fault {
    fn from(_: Unavailable) -> Self {
        Self::General(GeneralError::DependencyUnavailable {
            after: Duration::from_secs(1),
        })
    }
}

/// A signature with the name of the key that made it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChainSignature {
    /// The name of the key.
    pub key_name: String,
    /// 64 to 1,024 bytes.
    pub bytes: Vec<u8>,
}

/// The chain key of the ledger, held in the key service (`LED-071`).
pub trait ChainKey: Send + Sync {
    /// Signs the root of a block.
    fn sign<'a>(&'a self, root: &'a [u8; 32]) -> Pending<'a, Result<ChainSignature, Unavailable>>;

    /// Whether the signature over the root was made by the chain key with this name. A name
    /// that is not one of the chain key answers `false`.
    fn verify<'a>(
        &'a self,
        key_name: &'a str,
        root: &'a [u8; 32],
        signature: &'a [u8],
    ) -> Pending<'a, Result<bool, Unavailable>>;
}

/// The root statement of the chain `ledger` (proofs §12).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootStatement {
    /// Number of the statement, from 1 without a gap.
    pub n: u64,
    /// All journals in all blocks up to the head.
    pub count: u64,
    /// The root of the last block.
    pub head: [u8; 32],
    /// The head of the statement before; zeros for the first one.
    pub previous: [u8; 32],
}

/// Where root statements are handed to (`LED-072`).
pub trait Watch: Send + Sync {
    /// Hands over one statement. It may arrive again with the same content.
    fn hand<'a>(&'a self, statement: &'a RootStatement) -> Pending<'a, Result<(), Unavailable>>;
}

/// SHA-256 over the parts, each behind its length, so that no part can flow into the next.
pub(crate) fn digest<'a>(parts: impl IntoIterator<Item = &'a [u8]>) -> Result<[u8; 32], Fault> {
    let mut context = Context::new(&SHA256);
    for part in parts {
        let length = u64::try_from(part.len()).map_err(|_| Fault::Damaged("length"))?;
        context.update(&length.to_be_bytes());
        context.update(part);
    }
    <[u8; 32]>::try_from(context.finish().as_ref()).map_err(|_| Fault::Damaged("digest"))
}

/// The digest of one journal. The canonical bytes are the compact JSON of its values.
pub(crate) fn journal_digest(content: &str) -> Result<[u8; 32], Fault> {
    let value: serde_json::Value =
        serde_json::from_str(content).map_err(|_| Fault::Damaged("journal"))?;
    digest([&b"plux.ledger.journal.v1"[..], value.to_string().as_bytes()])
}

/// The root of a block over its number, the root before it and its journals in their order.
pub(crate) fn block_root(
    number: i64,
    previous: &[u8],
    journals: &[[u8; 32]],
) -> Result<[u8; 32], Fault> {
    let number = number.to_be_bytes();
    let head = [&b"plux.ledger.block.v1"[..], &number, previous];
    digest(
        head.into_iter()
            .chain(journals.iter().map(<[u8; 32]>::as_slice)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: LED-070.
    #[test]
    fn a_digest_changes_with_every_value_and_not_with_the_spacing() {
        let one = journal_digest(r#"["a", 1, null]"#).ok();
        assert_eq!(one, journal_digest(r#"["a",1,null]"#).ok());
        assert_ne!(one, journal_digest(r#"["a",2,null]"#).ok());
        assert_ne!(
            digest([&b"ab"[..], b"c"]).ok(),
            digest([&b"a"[..], b"bc"]).ok()
        );
        let root = block_root(1, &[0; 32], &[[1; 32], [2; 32]]).ok();
        assert_ne!(root, block_root(1, &[0; 32], &[[2; 32], [1; 32]]).ok());
        assert_ne!(root, block_root(2, &[0; 32], &[[1; 32], [2; 32]]).ok());
    }
}
