// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check of one entry of the lists of staff (proofs.md §4). Nothing of an entry is believed
//! before it has passed: what is signed is made here again from the members of the entry.

use std::collections::{BTreeMap, BTreeSet};

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};
use kit_db::RowId;
use kit_ids::StaffId;
use kit_request::{from_base64, to_base64url};
use proofs::{Effect, Hash, StaffContent, StaffKind, Word as _};
use serde_json::Value;

/// The right of an access administrator (staff.md §10).
pub(crate) const ADMINISTERS: &str = "wallet.staff.rights";
/// `staff.loosenWait`, the shortest that the document allows.
pub(super) const LOOSEN_WAIT_MS: u64 = 24 * 60 * 60 * 1000;
/// Bit 0: the person was present. Bit 2: the authenticator has checked the person.
const PRESENT_AND_CHECKED: u8 = 0x05;

/// The relying party and the two web origins of the cell.
#[derive(Clone, Default)]
pub(crate) struct Site {
    pub(crate) relying_party: String,
    pub(crate) portal: String,
    pub(crate) console: String,
}

/// A key that counts today: whose it is and its public key.
pub(crate) type Keys = BTreeMap<Vec<u8>, (RowId, Vec<u8>)>;

/// An assignment as an entry states it.
pub(crate) struct Stated {
    pub(crate) assignment: RowId,
    pub(crate) person: RowId,
    pub(crate) rights: Vec<String>,
    pub(crate) from: String,
    pub(crate) until: String,
    pub(crate) scoped: bool,
    pub(crate) ended: bool,
}

/// The bytes of an ID written with dashes.
fn uuid(text: &str) -> Option<RowId> {
    let hex: String = text.chars().filter(|c| *c != '-').collect();
    let bytes = crate::part::hex(&hex)?;
    Some(RowId::new(bytes.try_into().ok()?))
}

/// The ID with dashes, as the database writes it.
pub(crate) fn dashed(bytes: &[u8]) -> Option<String> {
    let mut out = String::new();
    for (at, byte) in bytes.iter().enumerate() {
        if matches!(at, 4 | 6 | 8 | 10) {
            out.push('-');
        }
        std::fmt::Write::write_fmt(&mut out, format_args!("{byte:02x}")).ok()?;
    }
    Some(out)
}

/// The row of a person named as `stf_`.
pub(crate) fn person(text: &str) -> Option<RowId> {
    Some(RowId::new(StaffId::parse(text).ok()?.to_bytes()))
}

fn texts(value: Option<&Value>) -> Option<Vec<String>> {
    match value {
        None => Some(Vec::new()),
        Some(value) => value
            .as_array()?
            .iter()
            .map(|one| one.as_str().map(str::to_owned))
            .collect(),
    }
}

pub(crate) fn stated(entry: &Value) -> Option<Stated> {
    let assignment = entry.get("assignment")?;
    let text = |name: &str| assignment.get(name)?.as_str();
    let scope = assignment.get("scope");
    let scoped = ["units", "places"].iter().any(|name| {
        let list = scope.and_then(|scope| scope.get(name));
        list.and_then(Value::as_array)
            .is_some_and(|list| !list.is_empty())
    });
    Some(Stated {
        assignment: uuid(text("id")?)?,
        person: person(text("personId")?)?,
        rights: texts(entry.get("rights"))?,
        from: text("from")?.to_owned(),
        until: text("until")?.to_owned(),
        scoped,
        ended: assignment.get("ended").and_then(Value::as_bool) == Some(true),
    })
}

fn quoted(text: &str) -> Option<String> {
    serde_json::to_string(text).ok()
}

fn list(texts: &[String]) -> Option<String> {
    let all: Vec<String> = texts.iter().map(|one| quoted(one)).collect::<Option<_>>()?;
    Some(format!("[{}]", all.join(", ")))
}

/// The text that `staff.assignment_text` of the module makes, whose hash was signed.
fn assignment_text(entry: &Value, stated: &Stated) -> Option<String> {
    let assignment = entry.get("assignment")?;
    let scope = assignment.get("scope");
    let member = |name: &str| scope.and_then(|scope| scope.get(name));
    let (step, currency) = match member("amountStep") {
        Some(money) => {
            let units = money.get("minorUnits")?;
            let units = match units.as_str() {
                Some(text) => text.parse::<i64>().ok()?,
                None => units.as_i64()?,
            };
            (
                units.to_string(),
                quoted(money.get("currencyCode")?.as_str()?)?,
            )
        }
        None => ("null".to_owned(), "null".to_owned()),
    };
    Some(format!(
        "[\"assignment\", {}, {}, {}, {}, {}, {step}, {currency}, {}, {}]",
        quoted(&dashed(stated.person.as_bytes())?)?,
        quoted(assignment.get("roleCode")?.as_str()?)?,
        list(&stated.rights)?,
        list(&texts(member("units"))?)?,
        list(&texts(member("places"))?)?,
        quoted(&stated.from)?,
        quoted(&stated.until)?,
    ))
}

/// The signed content of an entry, if it is the one that gives exactly this assignment.
fn content_of(entry: &Value, stated: &Stated, now: u64) -> Option<StaffContent> {
    let bytes = from_base64(entry.get("content")?.as_str()?)?;
    let content = StaffContent::read(&bytes).ok()?;
    let text = assignment_text(entry, stated)?;
    let reference = dashed(digest(&SHA256, text.as_bytes()).as_ref().get(..16)?)?;
    let whole = Hash::of(text.as_bytes());
    let fits = content.kind == StaffKind::read("access").ok()?
        && content.effect == Effect::read("loosens").ok()?
        && content.op.write() == "staff.AssignRole"
        && content.reference.write().starts_with(&reference)
        && content.digest == whole
        && content
            .not_before
            .as_millis()
            .saturating_add(LOOSEN_WAIT_MS)
            <= now;
    fits.then_some(content)
}

/// Who has signed, and whether at the safety console.
pub(super) struct Signed {
    pub(super) person: RowId,
    credential: Vec<u8>,
    nonce: Vec<u8>,
    pub(super) console: bool,
}

/// One signature as it was given.
pub(super) struct Given<'a> {
    pub(super) nonce: &'a [u8],
    pub(super) credential: &'a [u8],
    pub(super) authenticator: &'a [u8],
    pub(super) client: &'a [u8],
    pub(super) signature: &'a [u8],
}

impl Signed {
    /// Two persons with two keys.
    pub(super) fn apart(&self, other: &Self) -> bool {
        self.person != other.person
            && self.credential != other.credential
            && self.nonce != other.nonce
    }
}

fn signature(value: &Value, content: &StaffContent, site: &Site, keys: &Keys) -> Option<Signed> {
    let bytes = |name: &str| from_base64(value.get(name)?.as_str()?);
    let given = Given {
        nonce: &bytes("nonce")?,
        credential: &bytes("credentialId")?,
        authenticator: &bytes("authenticatorData")?,
        client: &bytes("clientDataJson")?,
        signature: &bytes("signature")?,
    };
    holds(&given, content, site, keys)
}

/// The signer, if the signature is one of a live key over exactly this content, made at the
/// portal or the console of this cell by a person who was present; nothing otherwise.
pub(super) fn holds(
    given: &Given<'_>,
    content: &StaffContent,
    site: &Site,
    keys: &Keys,
) -> Option<Signed> {
    let (person, public) = keys.get(given.credential)?;
    let challenge = content.challenge(given.nonce.try_into().ok()?).ok()?;
    let challenge = to_base64url(challenge.as_bytes());
    let client = given.client;
    let starts = |origin: &str| {
        let start = format!(
            r#"{{"type":"webauthn.get","challenge":"{challenge}","origin":"{origin}","crossOrigin":false"#
        );
        !origin.is_empty()
            && client.strip_prefix(start.as_bytes()).is_some_and(|rest| {
                rest == b"}" || (rest.starts_with(b",") && rest.ends_with(b"}"))
            })
    };
    let console = starts(&site.console);
    if !console && !starts(&site.portal) {
        return None;
    }
    let data = given.authenticator;
    let party = digest(&SHA256, site.relying_party.as_bytes());
    let marked = data.len() >= 37
        && data.starts_with(party.as_ref())
        && data
            .get(32)
            .is_some_and(|marks| marks & PRESENT_AND_CHECKED == PRESENT_AND_CHECKED);
    if !marked {
        return None;
    }
    let mut signed = data.to_vec();
    signed.extend_from_slice(digest(&SHA256, client).as_ref());
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, public)
        .verify(&signed, given.signature)
        .ok()?;
    Some(Signed {
        person: *person,
        credential: given.credential.to_vec(),
        nonce: given.nonce.to_vec(),
        console,
    })
}

/// Whether two access administrators have signed exactly this assignment, one of them in the
/// safety console, and the wait has passed. The subject does not sign.
pub(crate) fn passes(
    entry: &Value,
    stated: &Stated,
    (site, keys): (&Site, &Keys),
    administrators: &BTreeSet<RowId>,
    now: u64,
) -> bool {
    let Some(content) = content_of(entry, stated, now) else {
        return false;
    };
    let Some(given) = entry.get("signatures").and_then(Value::as_array) else {
        return false;
    };
    // Every signature that comes with the entry must hold.
    let found: Option<Vec<Signed>> = given
        .iter()
        .map(|one| signature(one, &content, site, keys))
        .collect();
    let Some([first, second]) = found.as_deref() else {
        return false;
    };
    !stated.rights.is_empty()
        && first.apart(second)
        && (first.console || second.console)
        && [first, second]
            .into_iter()
            .all(|one| one.person != stated.person && administrators.contains(&one.person))
}

/// The right that makes a signer count.
pub(crate) fn administers(rights: &[String]) -> bool {
    rights.iter().any(|right| right == ADMINISTERS)
}
