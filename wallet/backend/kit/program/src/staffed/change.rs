// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A change that staff have signed, as `staff.GetChange` answers it, made ready for the module
//! that carries it out. Nothing here decides whether the signatures hold: the receiver does, with
//! its own lists.

use kit_request::{from_base64, to_base64url};
use proofs::{Amount, Currency, Effect, Hash, Instant, StaffContent, StaffKind, Word as _};
use serde_json::Value;

use crate::part::hex;

/// What a change hands on.
pub struct Change {
    /// The operation that it is for.
    pub operation: String,
    /// The object that it is about.
    pub reference: String,
    /// The complete content that the signatures are over.
    pub content: Vec<u8>,
    /// Who has prepared it.
    pub prepared_by: String,
    /// Whether as many persons have signed as its class asks for.
    pub approved: bool,
    /// The header `wallet-signatures`: that of the person who has prepared it, and one that
    /// approves it.
    pub signatures: String,
}

fn text<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    value.get(name)?.as_str()
}

/// The word of an enumeration, such as `loosens` of `STAFF_CHANGE_EFFECT_LOOSENS`.
fn word(value: &Value, name: &str, prefix: &str) -> Option<String> {
    Some(text(value, name)?.strip_prefix(prefix)?.to_lowercase())
}

/// What the persons have signed, made again from the members of the change.
fn signed(change: &Value, complete: &[u8]) -> Option<StaffContent> {
    let digest = Hash::of(complete);
    if hex(text(change, "digest")?)? != digest.as_bytes() {
        return None;
    }
    let (amount, currency) = match change.get("amount").filter(|money| !money.is_null()) {
        Some(money) => {
            let units = text(money, "minorUnits")?.parse().ok()?;
            let currency = Currency::read(text(money, "currencyCode")?).ok()?;
            (Some(Amount::new(units).ok()?), Some(currency))
        }
        None => (None, None),
    };
    let to = match text(change, "to") {
        Some(to) => Some(proofs::Word::read(to).ok()?),
        None => None,
    };
    Some(StaffContent {
        kind: StaffKind::read(&word(change, "kind", "STAFF_CHANGE_KIND_")?).ok()?,
        op: proofs::Word::read(text(change, "op")?).ok()?,
        reference: proofs::Word::read(text(change, "ref")?).ok()?,
        digest,
        effect: Effect::read(&word(change, "effect", "STAFF_CHANGE_EFFECT_")?).ok()?,
        amount,
        currency,
        to,
        not_before: Instant::read(text(change, "preparedAt")?).ok()?,
        expires: Instant::read(text(change, "expiresAt")?).ok()?,
    })
}

/// The signature of the person who has prepared it, then one that approves it: that of the
/// console, where there is one.
fn two<'a>(signatures: &'a [Value], prepared_by: &str) -> Vec<&'a Value> {
    let of = |one: &&Value| text(one, "personId") == Some(prepared_by);
    let at_console = |one: &&Value| text(one, "origin") == Some("STAFF_SIGNATURE_ORIGIN_CONSOLE");
    let first = signatures.iter().find(of);
    let others = || signatures.iter().filter(|one| !of(one));
    let second = others().find(at_console).or_else(|| others().next());
    first.into_iter().chain(second).collect()
}

impl Change {
    /// Reads an answer of `staff.GetChange`. Nothing for one whose members do not fit together.
    #[must_use]
    pub fn read(answer: &Value) -> Option<Self> {
        let change = answer.get("change")?;
        let content = from_base64(text(change, "content")?)?;
        let statement = signed(change, &content)?.write().ok()?;
        let prepared_by = text(change, "preparedBy")?;
        // An answer leaves out a list without entries.
        let given = change.get("signatures").and_then(Value::as_array);
        let given = given.map_or(&[][..], Vec::as_slice);
        let header = two(given, prepared_by).into_iter().map(|one| {
            let evidence = one.get("evidence")?;
            let part = |name: &str| {
                let bytes = from_base64(text(evidence, name)?)?;
                Some(to_base64url(&bytes))
            };
            let parts = [
                to_base64url(statement.as_bytes()),
                part("nonce")?,
                part("credentialId")?,
                part("authenticatorData")?,
                part("clientDataJson")?,
                part("signature")?,
            ];
            Some(parts.join(";"))
        });
        let signatures: Option<Vec<String>> = header.collect();
        let state = text(change, "state")?;
        Some(Self {
            operation: text(change, "op")?.to_owned(),
            reference: text(change, "ref")?.to_owned(),
            content,
            prepared_by: prepared_by.to_owned(),
            approved: ["STAFF_CHANGE_STATE_APPROVED", "STAFF_CHANGE_STATE_APPLIED"]
                .contains(&state),
            signatures: signatures?.join(","),
        })
    }
}
