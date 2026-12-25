// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Samples of the statements about a person.

use proofs::{
    Amount, Channel, Closed as _, Effect, Hash, PinChannel, PinProof, PinPurpose, PinWay, Role,
    Session, SignInWay, Software, StaffContent, StaffKind, StaffSession, UssdInput,
};

use super::confirm::SESSION;
use super::meaning::code;
use super::{ENDS, MADE, Visitor, w};

pub const PERSON: &str = "pty_01jv0000000000000000000000";
pub const SOFTWARE_ID: &str = "0198c0de-0000-7000-8000-000000000001";

pub fn session() -> Session {
    Session {
        subject: w(PERSON),
        session: w(SESSION),
        role: Role::Customer,
        acting_for: None,
        bound_to: w(&proofs::Word::write(&Hash::of(b"phone key"))),
        channel: Channel::App,
        way: SignInWay::Device,
        at: w("2026-12-22T09:00:00.000Z"),
    }
}

pub fn pin_proof() -> PinProof {
    PinProof {
        subject: w(PERSON),
        purpose: PinPurpose::Approve,
        signed_hash: Hash::of(b"signed bytes"),
        channel: PinChannel::App,
        device: w("device-1"),
        set_at: w("2026-10-01T08:00:00.000Z"),
        set_by: PinWay::First,
    }
}

pub fn software() -> Software {
    Software {
        from: w("471930582684"),
        to: w("bank:CBETETAA:1000123456789"),
        to_name: w("Supplier & Sons"),
        amount: Amount::new(50_000).unwrap(),
        currency: w("ETB"),
        reference: w("INV-2026/118"),
    }
}

pub fn staff_session() -> StaffSession {
    StaffSession {
        subject: w("stf_01jv0000000000000000000000"),
        session: w(SESSION),
        key: Hash::of(b"browser key"),
    }
}

pub fn every_person(visitor: &mut impl Visitor) {
    every_session(visitor);
    visitor.visit("session of staff", "token-1", staff_session());
    let ways = PinWay::ALL.iter().cycle();
    let channels = PinChannel::ALL.iter().cycle();
    for ((purpose, set_by), channel) in PinPurpose::ALL.iter().zip(ways).zip(channels) {
        let body = PinProof {
            purpose: *purpose,
            set_by: *set_by,
            channel: *channel,
            ..pin_proof()
        };
        visitor.visit(&format!("PIN proof to {}", code(purpose)), "pin-1", body);
    }
    let start = UssdInput::start(w("operator-session-1"), &w("+251911223344"));
    visitor.visit("start on USSD", "input-1", start);
    let secret = UssdInput::secret(w("operator-session-1"), b"envelope");
    visitor.visit("secret on USSD", "input-2", secret);
    visitor.visit("software of a company", SOFTWARE_ID, software());
}

fn every_session(visitor: &mut impl Visitor) {
    let ussd = Session {
        bound_to: w("operator-session-1"),
        channel: Channel::Ussd,
        way: SignInWay::None,
        ..session()
    };
    visitor.visit("session on USSD", "token-1", ussd);
    let party = Some("pty_01jv0000000000000000000001");
    let outlet = Some("agt_01jv0000000000000000000000");
    for (role, channel, way, acting_for) in [
        (Role::Customer, Channel::App, SignInWay::Device, None),
        (Role::Agent, Channel::App, SignInWay::Pin, outlet),
        (Role::Merchant, Channel::Business, SignInWay::Key, party),
        (Role::Business, Channel::Business, SignInWay::Key, party),
        (Role::Partner, Channel::Partner, SignInWay::Code, None),
    ] {
        let body = Session {
            role,
            channel,
            way,
            acting_for: acting_for.map(w),
            ..session()
        };
        visitor.visit(&format!("session of a {}", code(role)), "token-1", body);
    }
}

/// A change of a fee, as staff sign it.
pub fn staff_content(complete: &[u8]) -> StaffContent {
    StaffContent {
        kind: StaffKind::Config,
        op: w("configuration.Activate"),
        reference: w("cfg_01jv0000000000000000000000/7"),
        digest: Hash::of(complete),
        effect: Effect::Neutral,
        amount: None,
        currency: None,
        to: None,
        not_before: w(MADE),
        expires: w(ENDS),
    }
}
