// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The continuity file (RCV-016): from it another system pays customers their money. Its form is
//! described in `reader/CONTINUITY.md`, and the reader beside that file shares no code with this.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use aws_lc_rs::aead::{AES_256_GCM, Aad, RandomizedNonceKey};
use proofs::{Algorithm, Word as _};
use tokio_postgres::Client;
use wallet_verify::roots::Signer;

use crate::books::{self, Line};
use crate::{Fault, db};

/// How far back the movements of a wallet go.
pub const MOVES_MS: u64 = 90 * 24 * 60 * 60 * 1000;

/// One wallet of the file.
#[derive(Clone, PartialEq, Eq)]
pub struct Wallet {
    /// The account.
    pub account: String,
    /// The owner's reference.
    pub owner: String,
    /// The currency.
    pub currency: String,
    /// The proven balance in minor units.
    pub balance: i64,
    /// The proven movements of 90 days.
    pub moves: Vec<Line>,
}

/// Every wallet of the books, at one moment, with the movements of the 90 days before `made_ms`.
///
/// # Errors
/// [`Fault::Database`] or [`Fault::Form`].
pub async fn wallets(books: &mut Client, made_ms: u64) -> Result<Vec<Wallet>, Fault> {
    let tx = books::snapshot(books).await?;
    let accounts = books::accounts(&tx).await?;
    let mut moves: BTreeMap<String, Vec<Line>> = BTreeMap::new();
    for line in books::lines(&tx, made_ms.saturating_sub(MOVES_MS)).await? {
        moves.entry(line.account.clone()).or_default().push(line);
    }
    tx.commit().await.map_err(db)?;
    let wallet = |account: books::Account| {
        Some(Wallet {
            owner: account.owner?,
            moves: moves.remove(&account.id).unwrap_or_default(),
            account: account.id,
            currency: account.currency,
            balance: account.balance,
        })
    };
    Ok(accounts.into_iter().filter_map(wallet).collect())
}

/// A field of a line: nothing that could end it or start another.
fn field(text: &str) -> Result<&str, Fault> {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_".contains(&b);
    if text.is_empty() || !text.bytes().all(plain) {
        return Err(Fault::Form);
    }
    Ok(text)
}

/// The content before it is sealed.
fn plain(wallets: &[Wallet]) -> Result<String, Fault> {
    let mut out = String::new();
    let mut totals: BTreeMap<&str, (u64, i64)> = BTreeMap::new();
    let mut lines = 0_u64;
    let mut count = || lines = lines.saturating_add(1);
    let written = |_| Fault::Form;
    for wallet in wallets {
        let (account, owner) = (field(&wallet.account)?, field(&wallet.owner)?);
        let currency = field(&wallet.currency)?;
        writeln!(
            out,
            "wallet {account} {owner} {currency} {}",
            wallet.balance
        )
        .map_err(written)?;
        count();
        for line in &wallet.moves {
            let (movement, kind) = (field(&line.movement)?, field(&line.kind)?);
            let way = if line.incoming { "in" } else { "out" };
            let (at, amount) = (line.created_ms, line.amount);
            writeln!(out, "move {movement} {at} {way} {amount} {kind}").map_err(written)?;
            count();
        }
        let total = totals.entry(currency).or_default();
        total.0 = total.0.checked_add(1).ok_or(Fault::Form)?;
        total.1 = total.1.checked_add(wallet.balance).ok_or(Fault::Form)?;
    }
    for (currency, (number, sum)) in totals {
        writeln!(out, "total {currency} {number} {sum}").map_err(written)?;
        count();
    }
    writeln!(out, "end {lines}").map_err(written)?;
    Ok(out)
}

/// Seals the wallets to the file key, which the custodians hold, and signs the whole file.
///
/// # Errors
/// [`Fault::Form`] for a field that would break a line, [`Fault::Port`] if the key service does
/// not answer or the signing key is of another algorithm than Ed25519.
pub fn write(
    cell: &str,
    made_ms: u64,
    wallets: &[Wallet],
    signer: &impl Signer,
    file_key: &[u8; 32],
) -> Result<Vec<u8>, Fault> {
    if !matches!(signer.algorithm(), Algorithm::EdDsa) {
        return Err(Fault::Port);
    }
    let mut sealed = plain(wallets)?.into_bytes();
    let kid = signer.kid().write();
    let (cell, kid) = (field(cell)?, field(&kid)?);
    let length = sealed.len().checked_add(AES_256_GCM.tag_len());
    let length = length.ok_or(Fault::Form)?;
    let head =
        format!("wallet-continuity 1\ncell {cell}\nmade {made_ms}\nkid {kid}\nlength {length}\n");
    // The key makes its own random nonce, so none is ever used twice by a mistake of a caller.
    let key = RandomizedNonceKey::new(&AES_256_GCM, file_key).map_err(|_| Fault::Port)?;
    let nonce = key
        .seal_in_place_append_tag(Aad::from(head.as_bytes()), &mut sealed)
        .map_err(|_| Fault::Port)?;
    let hex = nonce.as_ref().iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    });
    let mut file = format!("{head}nonce {hex}\n").into_bytes();
    file.append(&mut sealed);
    let signature = signer.sign(&file).map_err(|_| Fault::Port)?;
    file.extend(signature);
    Ok(file)
}
