// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Two persons of the staff have signed exactly this registration (`contracts/proofs.md` §4).

use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};
use proofs::{Effect, Hash, Instant, StaffContent, StaffKind, Word as _};

use crate::{Approver, Installation, StaffSignature};

const LARGEST: usize = 2048;
/// The operation that the signers name.
const OPERATION: &str = "gate.Register";

/// Two different persons with two different keys have signed one content that is for exactly
/// these bytes. `now` is absent for what the gate has accepted before: the time window of the
/// signatures has then been checked.
pub(crate) fn two_signed(
    installation: &Installation,
    signatures: &[StaffSignature],
    registration: &[u8],
    now: Option<Instant>,
) -> bool {
    let [first, second] = signatures else {
        return false;
    };
    let one = |signature| signed(installation, signature, now);
    let (Some((a, key_a)), Some((b, key_b))) = (one(first), one(second)) else {
        return false;
    };
    first.content == second.content
        && a.staff != b.staff
        && a.public != b.public
        && key_a.kind == StaffKind::Config
        && key_a.op.as_str() == OPERATION
        && key_a.reference == installation.system
        && key_a.effect == Effect::Loosens
        && key_a.compare(registration).is_ok()
        && key_b.compare(registration).is_ok()
}

fn signed<'a>(
    installation: &'a Installation,
    signature: &StaffSignature,
    now: Option<Instant>,
) -> Option<(&'a Approver, StaffContent)> {
    let (authenticator, client) = (&signature.authenticator_data, &signature.client_data_json);
    if authenticator.len() > LARGEST || client.len() > LARGEST {
        return None;
    }
    let content = StaffContent::read(signature.content.as_bytes()).ok()?;
    if now.is_some_and(|now| now < content.not_before || now >= content.expires) {
        return None;
    }
    let approver = installation
        .approvers
        .iter()
        .find(|one| one.credential == signature.credential)?;
    let origins = &installation.origins;
    let challenge = content.challenge(&signature.nonce).ok()?.write();
    if ![&origins.portal, &origins.console]
        .iter()
        .any(|origin| begins_with(client, &challenge, origin))
    {
        return None;
    }
    let (relying_party, rest) = authenticator.split_at_checked(32)?;
    let marks = *rest.first()?;
    // Present and verified.
    let fits = relying_party == Hash::of(origins.relying_party.as_bytes()).as_bytes()
        && rest.len() >= 5
        && marks & 5 == 5;
    let signed = [authenticator.as_slice(), Hash::of(client).as_bytes()].concat();
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, &approver.public)
        .verify(&signed, &signature.signature)
        .ok()?;
    fits.then_some((approver, content))
}

fn begins_with(client: &[u8], challenge: &str, origin: &str) -> bool {
    let start = format!(
        r#"{{"type":"webauthn.get","challenge":"{challenge}","origin":"{origin}","crossOrigin":false"#
    );
    client
        .strip_prefix(start.as_bytes())
        .is_some_and(|rest| rest == b"}" || (rest.starts_with(b",") && rest.ends_with(b"}")))
}
