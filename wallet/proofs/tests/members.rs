// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The members of each type: what comes back, what is missing or unknown, what fits together.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{
    Common, Connector, Draft, Exit, Expected, Instruction, Keys, Kind, Permit, Refusal, Seen, Stop,
    Word as _,
};
use support::{
    AUDIENCE, CELL, ED25519, ENDS, ISSUER, Judged, MADE, P256, PERMIT_ID, Register, Visitor,
    accept, audience_of, common, common_of, every_type, expected, instruction, needs_two, permit,
    right, w,
};

struct RoundTrip(usize);

impl Visitor for RoundTrip {
    fn visit<T: Judged>(&mut self, name: &str, jti: &str, body: T) {
        for (key, other) in [(&P256, &ED25519), (&ED25519, &P256)] {
            let common = common_of(jti, &body);
            let made = key.make(&common, &body);
            assert_eq!(format!("{made:?}"), "Statement(..)");
            let cell = w(CELL);
            let expected = Expected {
                audience: audience_of::<T>(),
                ..expected(&cell)
            };
            let second = needs_two::<T>().then(|| other.make(&common, &body));
            let keys = [key, other].map(|key| key.entry::<T>(ISSUER, CELL)).into();
            let keys = Keys::new(keys).unwrap();
            let checked = T::judge(made, second.as_ref(), &expected, &keys, Register::First)
                .unwrap_or_else(|refusal| panic!("{name}: {refusal}"));
            assert!(
                *checked.common() == common && *checked.body() == body,
                "{name}"
            );
            self.0 = self.0.saturating_add(1);
        }
    }
}

// Verifies: PRF-001, PRF-002, PRF-014.
#[test]
fn every_type_comes_back_with_both_methods() {
    let mut visitor = RoundTrip(0);
    every_type(&mut visitor);
    assert_eq!(visitor.0, 2 * 66);
}

// Verifies: PRF-001.
#[test]
fn a_missing_or_unknown_member_is_refused() {
    let keys = P256.keys::<Permit>();
    let header = P256.header("wallet-permit");
    let payload = support::unbase64url(right(&P256).split('.').nth(1).unwrap());
    let object = || proofs::Object::read(payload.as_bytes(), 8192).unwrap();
    for name in ["aud", "cell", "env", "exp", "iat", "iss", "jti"] {
        let mut without = object();
        without.take(name).unwrap();
        let text = P256.sign_raw(&header, &without.write());
        assert_eq!(
            accept::<Permit>(&text, &keys).err(),
            Some(Refusal::Form),
            "{name}"
        );
    }
    for name in [
        "amount",
        "connector",
        "currency",
        "instruction",
        "op",
        "request_key",
        "to_hash",
    ] {
        let mut without = object();
        without.take(name).unwrap();
        let text = P256.sign_raw(&header, &without.write());
        assert_eq!(
            accept::<Permit>(&text, &keys).err(),
            Some(Refusal::Content),
            "{name}"
        );
    }
    let mut more = object();
    more.put("not_after", proofs::Value::Text(ENDS.to_owned()))
        .unwrap();
    let text = P256.sign_raw(&header, &more.write());
    assert_eq!(accept::<Permit>(&text, &keys).err(), Some(Refusal::Content));
}

fn draft<T: Kind>(common: &Common, body: &T) -> Option<Refusal> {
    Draft::new(P256.alg, &w(P256.kid), common, body).err()
}

// Verifies: PRF-001, PRF-002.
#[test]
fn what_every_receiver_would_refuse_is_not_made() {
    let itr = common("itr_01jv0000000000000000000000");
    let prm = common(PERMIT_ID);
    let backwards = Common {
        exp: w(MADE),
        ..prm.clone()
    };
    assert_eq!(draft(&backwards, &permit()), Some(Refusal::Time));
    assert_eq!(draft(&itr, &permit()), Some(Refusal::Content));
    assert_eq!(
        draft(
            &Common {
                aud: vec![],
                ..prm.clone()
            },
            &permit()
        ),
        Some(Refusal::Content)
    );
    let half = Permit {
        op: None,
        ..permit()
    };
    assert_eq!(draft(&prm, &half), Some(Refusal::Content));
    let long = Permit {
        request_key: w(&"k".repeat(8192)),
        ..permit()
    };
    assert_eq!(draft(&prm, &long), Some(Refusal::Size));
    assert_eq!(draft(&itr, &instruction()), None);
    let cash = Instruction {
        exit: Exit::Cash,
        ..instruction()
    };
    assert_eq!(draft(&itr, &cash), Some(Refusal::Content));
    let nameless = Instruction {
        connector: None,
        ..instruction()
    };
    assert_eq!(draft(&itr, &nameless), Some(Refusal::Content));
    let later = Instruction {
        not_after: w("2026-12-24T00:00:00.000Z"),
        ..instruction()
    };
    assert_eq!(draft(&itr, &later), Some(Refusal::Content));
}

struct Members(usize);

impl Visitor for Members {
    fn visit<T: Judged>(&mut self, name: &str, jti: &str, body: T) {
        let day = common_of(jti, &body);
        let short = Common {
            exp: w("2026-12-22T09:20:04.120Z"),
            ..day.clone()
        };
        let wanted = match name {
            _ if name.starts_with("connector, payee") => Some(Refusal::Time),
            _ if name.starts_with("instruction") => Some(Refusal::Content),
            _ => None,
        };
        assert_eq!(draft(&short, &body), wanted, "{name}");
        self.0 = self.0.saturating_add(usize::from(wanted.is_some()));
    }
}

// Verifies: PRF-001.
#[test]
fn a_payee_statement_lives_a_day_and_an_instruction_until_not_after() {
    let mut members = Members(0);
    every_type(&mut members);
    assert_eq!(members.0, 4 + 11);
}

// Verifies: PRF-001.
#[test]
fn members_that_do_not_fit_each_other_are_refused_by_the_receiver() {
    let stop = common("stp_01jv0000000000000000000000");
    let body = |scope: &str, level: &str| {
        let common = format!(
            r#"{{"action":"stop","aud":["{AUDIENCE}"],"cell":"{CELL}","env":"live","exp":"{ENDS}","iat":"{MADE}","iss":"{ISSUER}","jti":"{}""#,
            stop.jti.as_str()
        );
        format!(r#"{common}{level},"n":"1","reason":"r","scope":"{scope}"}}"#)
    };
    let keys = P256.keys::<Stop>();
    for (scope, level, refusal) in [
        ("cell", r#","level":"safe""#, None),
        ("cell", "", Some(Refusal::Content)),
        ("exit:bank", r#","level":"safe""#, Some(Refusal::Content)),
        ("exit:bank", "", None),
        ("exit:moon", "", Some(Refusal::Scope)),
    ] {
        let text = P256.sign_raw(&P256.header("wallet-stop"), &body(scope, level));
        assert_eq!(
            accept::<Stop>(&text, &keys).err(),
            refusal,
            "{scope} {level}"
        );
    }
}

// Verifies: PRF-001.
#[test]
fn a_connector_statement_of_an_unknown_kind_is_refused() {
    let keys = P256.keys::<Connector>();
    let payload = |kind: &str| {
        format!(
            r#"{{"aud":["{AUDIENCE}"],"cell":"{CELL}","connector":"c","env":"live","exp":"{ENDS}","external_ref":"e","iat":"{MADE}","iss":"{ISSUER}","jti":"j","kind":"{kind}","match":"exact","name_hash":"{hash}","raw_hash":"{hash}","to_hash":"{hash}"}}"#,
            hash = proofs::Hash::of(b"").write()
        )
    };
    let header = P256.header("wallet-connector");
    let payee = accept::<Connector>(&P256.sign_raw(&header, &payload("payee")), &keys);
    assert!(payee.is_ok_and(|body| matches!(body.seen, Seen::Payee(_))));
    for kind in ["inbound", "person", "else"] {
        let text = P256.sign_raw(&header, &payload(kind));
        assert_eq!(
            accept::<Connector>(&text, &keys).err(),
            Some(Refusal::Content),
            "{kind}"
        );
    }
}

/// The most days that a statement of a type may live: the time after which its key is exchanged.
struct Longest;

impl Visitor for Longest {
    fn visit<T: Judged>(&mut self, name: &str, jti: &str, body: T) {
        if body.life().is_some() || T::TYP == Instruction::TYP {
            return;
        }
        let days: u64 = match T::TYP {
            "wallet-software" => 1,
            "wallet-root" => 366,
            "wallet-witness" => 732,
            "wallet-staff-keys" => 1830,
            _ => 90,
        };
        let right = common_of(jti, &body);
        let after = |millis: u64| {
            let end = right
                .iat
                .as_millis()
                .saturating_add(days.saturating_mul(86_400_000));
            Common {
                exp: proofs::Instant::from_millis(end.saturating_add(millis)).unwrap(),
                ..right.clone()
            }
        };
        assert_eq!(draft(&after(0), &body), None, "{name}");
        assert_eq!(draft(&after(1), &body), Some(Refusal::Time), "{name}");
    }
}

// Verifies: PRF-001. An end in the year 9999 would outlive every key.
#[test]
fn no_statement_outlives_its_key() {
    every_type(&mut Longest);
    let keys = P256.keys::<Permit>();
    let payload = support::unbase64url(right(&P256).split('.').nth(1).unwrap());
    let forever = payload.replace(ENDS, "9999-12-31T23:59:59.999Z");
    let text = P256.sign_raw(&P256.header(Permit::TYP), &forever);
    assert_eq!(accept::<Permit>(&text, &keys).err(), Some(Refusal::Time));
}
