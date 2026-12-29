// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The situations in which a passkey, a phone or a PIN is changed.

use identity::op;
use kit_contract::{PersonalText, Value, Wire};

use crate::passkeys::{Authenticator, addition};
use crate::phone::base64;
use crate::stage::{
    OLD_PHONE, PASS, PHONE, Staged, add_phone, caller, encoded, pin_case, real_sealed,
    sample_sealed, text, with_pins,
};
use crate::stage_signin::answer_number;
use crate::world::{ORIGIN, PARTY, PhoneKey, shown};

/// The passkey of the samples, added by the module.
pub(crate) async fn passkey(staged: &mut Staged) {
    let authenticator = Authenticator::new(1);
    let number = answer_number(staged).await;
    let mut request = addition(&authenticator, &number, ORIGIN);
    request.name = PersonalText::new("Office key".to_owned());
    let admitted = caller::<op::AddPasskey>();
    let mut context = staged.world.context();
    let sign_in = &staged.world.sign_in;
    let added = sign_in.add_passkey(&mut context, &admitted, request).await;
    added.unwrap();
    let real = authenticator.credential();
    staged.swaps.push((text("passkey-1"), text(real.as_str())));
}

/// What the authenticator of the portal sends for the two requests of the samples.
pub(crate) async fn new_passkey(staged: &mut Staged) {
    let authenticator = Authenticator::new(2);
    let number = answer_number(staged).await;
    let good = addition(&authenticator, &number, ORIGIN).write();
    let foreign = addition(&authenticator, &number, "https://elsewhere.example").write();
    let part = |value: &Value, name: &str| value.get(name).cloned().unwrap();
    staged.swaps.extend([
        (text("passkey-2"), part(&good, "credentialId")),
        (encoded(b"attestation object"), part(&good, "attestation")),
        (encoded(b"client data"), part(&good, "clientData")),
        (
            encoded(b"client data of another address"),
            part(&foreign, "clientData"),
        ),
    ]);
}

/// The other phone that is removed, and the PIN service that forgets it.
pub(crate) fn old_and_removable(mut staged: Staged) -> Staged {
    let (phone, approval) = (PhoneKey::new(), PhoneKey::new());
    let pass = phone.thumbprint();
    add_phone(
        &staged.world,
        OLD_PHONE,
        "Old phone",
        (&pass, &phone, &approval),
    );
    let request = format!(r#"{{"partyId": "{PARTY}", "phoneKey": "{pass}"}}"#);
    let end = format!(r#""answer": {{"phoneKey": "{pass}"}}"#);
    let case = pin_case("EndPhone", &request, &end);
    staged.world = with_pins(staged.world, &[case]);
    staged
}

/// The entries of a new PIN, signed by the phone, and what the PIN service says to them.
pub(crate) fn pin_change(mut staged: Staged, given: &str) -> Staged {
    let mut envelopes = Vec::new();
    for label in ["pin_new", "pin_again", "pin_present"] {
        let signed = format!("content {label}");
        let real = real_sealed(&staged.phone_key, label, signed.as_bytes());
        staged.swaps.push((sample_sealed(label), real));
        envelopes.push(format!(
            r#"{{"envelope": "{}", "content": "{}", "shown": "{}"}}"#,
            base64(label.as_bytes()),
            base64(signed.as_bytes()),
            base64(shown().as_bytes()),
        ));
    }
    let other = real_sealed(&staged.phone_key, "pin_new of another", b"content pin_new");
    let sample = sample_sealed("pin_new of somebody else");
    staged.swaps.push((sample, other.clone()));
    let end = match given {
        "the chosen PIN is one of the last five" => r#""refusal": {"code": "WLT-1355"}"#,
        "the two entries of the new PIN differ" => r#""refusal": {"code": "WLT-1366"}"#,
        "the present PIN is wrong" => {
            r#""refusal": {"code": "WLT-1358", "values": {"attemptsLeft": 4}}"#
        }
        _ => r#""answer": {"pinSetAt": "2026-12-01T09:15:04.120Z", "pinWay": "PIN_WAY_CHANGED"}"#,
    };
    let maker = format!(r#"{{"phone": {{"deviceId": "{PHONE}", "phoneKey": "{PASS}"}}}}"#);
    let request = |first: &str| {
        format!(
            r#"{{"partyId": "{PARTY}", "entries": {{"first": {first}, "second": {},
            "present": {}, "firstMaker": {maker}, "secondMaker": {maker},
            "presentMaker": {maker}}}}}"#,
            envelopes[1], envelopes[2]
        )
    };
    let field = |name: &str| other.get(name).and_then(Value::as_str).unwrap();
    let foreign = format!(
        r#"{{"envelope": "{}", "content": "{}", "shown": "{}"}}"#,
        field("envelope"),
        field("content"),
        field("shown")
    );
    let cases = [
        pin_case("SetPin", &request(&envelopes[0]), end),
        pin_case(
            "SetPin",
            &request(&foreign),
            r#""refusal": {"code": "WLT-1356"}"#,
        ),
    ];
    staged.world = with_pins(staged.world, &cases);
    staged
}
