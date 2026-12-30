// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money that leaves without a customer: the classes `staff` and `rule`.

use proofs::{
    Amount, Currency, Date, Effect, Exit, Hash, Instruction, Money, Owner, ProofClass,
    StaffContent, StaffKind, Word as _,
};

use super::bench::{Pair, asks, books, etb, id, money, noon, party, text};
use super::cell::Cell;
use crate::decision::facts::Registered;
use crate::decision::order;
use crate::decision::settle::Books;
use crate::decision::staffed::complete;
use crate::home::Desk;
use crate::refusal::GuardError::{self, AlreadyUsed, ContentDiffers, EvidenceInvalid};
use crate::request::{Evidence, PermitRequest, StaffSignature};
use crate::staff::{Assigned, Credential, Right};
use crate::time::{DAY, HOUR, after, before};

pub(crate) const ACCOUNT: &str = "bank:CBE:100200300";
const PREPARE: &str = "wallet.settlement.prepare";
const APPROVE: &str = "wallet.settlement.approve";

pub(crate) fn credential(n: u8) -> Credential {
    Credential {
        staff: format!("stf-{n}"),
        id: vec![n; 16],
        public: Pair::new(210 + n).public,
        first_day: Date::new(2026, 1, 1).unwrap(),
        last_day: Date::new(2027, 1, 1).unwrap(),
        acts_from: before(noon(), DAY),
        ended: false,
        by_ceremony: false,
    }
}

pub(crate) fn assigned(n: u8, right: &str) -> Assigned {
    Assigned {
        staff: format!("stf-{n}"),
        right: Right::Permission(right.into()),
        first_day: Date::new(2026, 1, 1).unwrap(),
        last_day: Date::new(2027, 1, 1).unwrap(),
        acts_from: before(noon(), DAY),
        ended: false,
    }
}

/// The signature of person `n` with their security key, given at this origin.
pub(crate) fn signed(n: u8, content: &StaffContent, origin: &str) -> StaffSignature {
    let nonce = [n; 32];
    let challenge = content.challenge(&nonce).unwrap().write();
    let client = format!(
        r#"{{"type":"webauthn.get","challenge":"{challenge}","origin":"{origin}","crossOrigin":false}}"#
    )
    .into_bytes();
    let mut authenticator = Hash::of(b"test").as_bytes().to_vec();
    authenticator.extend([5, 0, 0, 0, 1]);
    let bytes = [authenticator.as_slice(), Hash::of(&client).as_bytes()].concat();
    StaffSignature {
        content: content.write().unwrap(),
        nonce,
        credential: vec![n; 16],
        signature: Pair::new(210 + n).sign_asn1(&bytes),
        authenticator_data: authenticator,
        client_data_json: client,
    }
}

pub(crate) const CONSOLE: &str = "https://console.test";
pub(crate) const PORTAL: &str = "https://portal.test";

fn institution() -> Owner {
    Owner::Institution(id("ins", 1))
}

fn registered(owner: Owner) -> Registered {
    Registered {
        id: "destination-1".into(),
        to_hash: Hash::of(ACCOUNT.as_bytes()),
        owner,
        usable_from: before(noon(), DAY),
        cap_day: money(100_000_000),
    }
}

fn cell(owner: Owner) -> Cell {
    let mut cell = Cell::new();
    cell.books = Books {
        cover: books(party(1)).cover,
        ..books(party(1))
    };
    cell.books.cover.as_mut().unwrap().owner = owner.clone();
    cell.registers.destination = Some(registered(owner));
    cell.registers.staff.credentials = (1..=3).map(credential).collect();
    cell.registers.staff.assigned = vec![
        assigned(1, PREPARE),
        assigned(2, APPROVE),
        assigned(3, APPROVE),
    ];
    cell
}

fn withdraw(body: &mut Instruction) {
    body.act = text("income_withdrawal");
    body.exit = Exit::Settlement;
    body.class = ProofClass::Staff;
    body.payer = institution();
    body.to = text(ACCOUNT);
}

/// What staff sign for this instruction.
fn content(cell: &Cell, instruction: &str) -> StaffContent {
    let mut desk = Desk::new(&cell.home, cell.now);
    let order = order::open(&mut desk, instruction).unwrap();
    StaffContent {
        kind: StaffKind::Batch,
        op: text("settlement.Approve"),
        reference: text(&order.movement),
        digest: Hash::of(complete(&order).unwrap().as_bytes()),
        effect: Effect::Neutral,
        amount: Some(Amount::new(order.amount.minor_units()).unwrap()),
        currency: Some(etb()),
        to: Some(text(&order.to_hash.write())),
        not_before: before(cell.now, HOUR),
        expires: after(cell.now, HOUR),
    }
}

fn two(content: &StaffContent) -> Vec<StaffSignature> {
    vec![signed(1, content, PORTAL), signed(2, content, CONSOLE)]
}

fn staffed(cell: &Cell, signatures: Vec<StaffSignature>) -> PermitRequest {
    let evidence = Evidence::Staff {
        signatures,
        item: None,
    };
    asks(cell.instruction(withdraw), vec![evidence])
}

// Verifies: GRD-002, GRD-009.
#[test]
fn two_of_the_staff_pay_once_to_a_registered_account() {
    let mut cell = cell(institution());
    let content = content(&cell, &cell.instruction(withdraw));
    let request = staffed(&cell, two(&content));
    let decided = cell.decide(&request).unwrap();
    cell.remember(&decided);
    let mut again = request.clone();
    again.instruction = cell.instruction_no(2, withdraw);
    // The signatures name the first movement.
    assert_eq!(cell.refusal(&again), ContentDiffers);
}

// Verifies: GRD-009.
#[test]
fn a_signature_of_the_staff_with_one_part_wrong_is_refused() {
    let base = cell(institution());
    let good = content(&base, &base.instruction(withdraw));
    let refused = |cell: &Cell, signatures| cell.refusal(&staffed(cell, signatures));
    let one = || signed(1, &good, PORTAL);
    let second = || signed(2, &good, CONSOLE);
    assert_eq!(refused(&base, vec![]), EvidenceInvalid);
    assert_eq!(refused(&base, vec![one()]), EvidenceInvalid);
    assert_eq!(refused(&base, vec![one(), one()]), EvidenceInvalid);
    assert_eq!(refused(&base, vec![second(), one()]), EvidenceInvalid);
    let third = signed(3, &good, CONSOLE);
    assert_eq!(
        refused(&base, vec![one(), second(), third]),
        EvidenceInvalid
    );
    let elsewhere = signed(2, &good, "https://elsewhere.test");
    assert_eq!(refused(&base, vec![one(), elsewhere]), EvidenceInvalid);
    let mut broken = second();
    broken.signature[10] ^= 1;
    assert_eq!(refused(&base, vec![one(), broken]), EvidenceInvalid);
    let mut unchecked = second();
    unchecked.authenticator_data[32] = 1;
    assert_eq!(refused(&base, vec![one(), unchecked]), EvidenceInvalid);
    let signed_both = |change: fn(&mut StaffContent)| {
        let mut content = good.clone();
        change(&mut content);
        refused(&base, two(&content))
    };
    assert_eq!(
        signed_both(|c| c.kind = StaffKind::Reversal),
        EvidenceInvalid
    );
    assert_eq!(signed_both(|c| c.expires = noon()), EvidenceInvalid);
    assert_eq!(
        signed_both(|c| c.not_before = after(noon(), 1)),
        EvidenceInvalid
    );
    assert_eq!(
        signed_both(|c| c.amount = Some(Amount::new(50_001).unwrap())),
        ContentDiffers
    );
    assert_eq!(
        signed_both(|c| c.currency = Some(Currency::read("USD").unwrap())),
        ContentDiffers
    );
    assert_eq!(signed_both(|c| c.to = Some(text("other"))), ContentDiffers);
    assert_eq!(signed_both(|c| c.reference = text("other")), ContentDiffers);
    assert_eq!(
        signed_both(|c| c.digest = Hash::of(b"other")),
        ContentDiffers
    );
    let with = |change: fn(&mut Cell)| {
        let mut cell = cell(institution());
        change(&mut cell);
        refused(&cell, two(&good))
    };
    assert_eq!(
        with(|c| c.registers.staff.credentials[1].ended = true),
        EvidenceInvalid
    );
    assert_eq!(
        with(|c| c.registers.staff.credentials[1].acts_from = after(noon(), 1)),
        EvidenceInvalid
    );
    assert_eq!(
        with(|c| c.registers.staff.credentials[1].last_day = Date::new(2026, 12, 22).unwrap()),
        EvidenceInvalid
    );
    assert_eq!(
        with(|c| c.registers.staff.assigned[1].ended = true),
        EvidenceInvalid
    );
    assert_eq!(
        with(|c| {
            c.registers.staff.gone.insert("stf-1".into());
        }),
        EvidenceInvalid
    );
    assert_eq!(with(|c| c.registers.destination = None), EvidenceInvalid);
    assert_eq!(
        with(|c| c.registers.destination.as_mut().unwrap().to_hash = Hash::of(b"other")),
        EvidenceInvalid
    );
    assert!(matches!(
        with(|c| c.registers.destination.as_mut().unwrap().usable_from = after(noon(), 1)),
        GuardError::DestinationWaiting { .. }
    ));
}

// Verifies: GRD-009.
#[test]
fn above_the_step_the_approving_one_signs_in_the_safety_console() {
    let cell = cell(institution());
    let large = |body: &mut Instruction| {
        withdraw(body);
        body.amount = Amount::new(10_000_001).unwrap();
    };
    let content = content(&cell, &cell.instruction(large));
    let request = |origin| {
        let signatures = vec![signed(1, &content, PORTAL), signed(2, &content, origin)];
        let evidence = Evidence::Staff {
            signatures,
            item: None,
        };
        asks(cell.instruction(large), vec![evidence])
    };
    assert_eq!(cell.refusal(&request(PORTAL)), EvidenceInvalid);
    assert!(cell.decide(&request(CONSOLE)).is_ok());
}

fn settle(body: &mut Instruction) {
    body.act = text("settlement_payout");
    body.exit = Exit::Settlement;
    body.class = ProofClass::Rule;
    body.to = text(ACCOUNT);
}

// Verifies: GRD-002, GRD-009.
#[test]
fn a_rule_pays_only_to_the_account_of_the_one_whose_money_it_is() {
    let owner = Owner::Party(party(1));
    let mut cell = cell(owner);
    let request = asks(cell.instruction(settle), Vec::new());
    let decided = cell.decide(&request).unwrap();
    cell.remember(&decided);
    let refused = |change: fn(&mut Registered)| {
        let mut cell = self::cell(Owner::Party(party(1)));
        change(cell.registers.destination.as_mut().unwrap());
        cell.refusal(&asks(cell.instruction(settle), Vec::new()))
    };
    assert_eq!(
        refused(|d| d.owner = Owner::Party(party(2))),
        EvidenceInvalid
    );
    assert_eq!(refused(|d| d.to_hash = Hash::of(b"other")), EvidenceInvalid);
    assert!(matches!(
        refused(|d| d.cap_day = Money::new(1, etb()).unwrap()),
        GuardError::CapReached { .. }
    ));
    // Above the step the rule alone is not enough.
    let large = |body: &mut Instruction| {
        settle(body);
        body.amount = Amount::new(10_000_001).unwrap();
    };
    let request = asks(cell.instruction_no(2, large), Vec::new());
    assert_eq!(cell.refusal(&request), EvidenceInvalid);
    // The same movement again.
    cell.books.attempts.push(crate::decision::settle::Attempt {
        instruction: Hash::of(b"first"),
        permit: Some(Hash::of(b"permit")),
        posting: false,
        expires: after(noon(), HOUR),
        amount: 50_000,
        currency: "ETB".into(),
        charges: 0,
        evidence: None,
        dead: false,
    });
    let again = asks(cell.instruction(settle), Vec::new());
    assert_eq!(cell.refusal(&again), AlreadyUsed);
}
