// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The pass of a request: what is accepted and every way in which it is refused.
#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing
)]

mod support;

use kit_contract::{
    Access, Admitted, Approval, Call, Caller, Channel, Declared, Effect, Module, Operation,
};
use kit_errors::GeneralError;
use kit_request::{Checker, PassFault, Received, SessionState, staff_signatures};
use proofs::{Channel as Line, SignInWay};
use std::fmt::Write as _;
use support::{
    BARE, CONTENT, END, Make, NOW, OPEN_ACCOUNT, PARTY, PAYEES, POST, QUOTE, SUBMIT, Signer, World,
    at, b64, keyed_pass, op, staff_signature, thumbprint,
};

fn member(pass: &str, name: &str) -> String {
    let after = pass.split(&format!("\"{name}\":\"")).nth(1).unwrap();
    after.split('"').next().unwrap().to_owned()
}

fn refused(found: Result<kit_request::Passed, PassFault>) -> PassFault {
    found.err().unwrap()
}

// Verifies: PRF-016, ARC-087.
#[test]
fn a_pass_is_accepted_for_its_operation_and_content_and_carries_the_person() {
    let world = World::new();
    let pass = world.pass(&Make::of("movement.Submit", &world.phone));
    let passed = world.check("engine", &pass, &SUBMIT, NOW).unwrap();
    assert_eq!(passed.party(), Some(world.party));
    assert_eq!(passed.session(), Some(world.session));
    assert_eq!(passed.role(), Caller::Customer);
    assert_eq!(passed.way(), Some(SignInWay::Pin));
    assert!(passed.acting_for().is_none());
    let person = passed.person([], at(NOW)).unwrap();
    assert_eq!(person.party(), Some(world.party));
    assert_eq!(person.channel(), Channel::App);
    let shown = format!("{passed:?}");
    assert!(!shown.contains(&world.party.to_string()), "{shown}");
}

// Verifies: PRF-016. Example: ARC-087/b.
#[test]
fn a_pass_for_another_operation_or_content_is_refused() {
    let world = World::new();
    let balance = world.pass(&Make::of("wallet.GetBalance", &world.phone));
    let found = world.check("service/transfers", &balance, &PAYEES, NOW + 10_000);
    assert_eq!(refused(found), PassFault::Operation);
    // A pass that only reads never leads to a change.
    let found = world.check("engine", &balance, &POST, NOW);
    assert_eq!(refused(found), PassFault::Operation);
    let found = world.check("engine", &balance, &QUOTE, NOW);
    assert_eq!(refused(found), PassFault::Operation);
    let mut other = Make::of("movement.Submit", &world.phone);
    other.content = b"{}";
    let found = world.check("engine", &world.pass(&other), &SUBMIT, NOW);
    assert_eq!(refused(found), PassFault::Content);
    let unknown = world.pass(&Make::of("movement.Everything", &world.phone));
    let found = world.check("engine", &unknown, &POST, NOW);
    assert_eq!(refused(found), PassFault::Operation);
}

// Verifies: ARC-087.
#[test]
fn the_parts_below_and_the_service_on_the_way_take_the_same_pass() {
    let world = World::new();
    let submit = world.pass(&Make::of("movement.Submit", &world.phone));
    let payout = world.pass(&Make::of("settlement.PayOutNow", &world.phone));
    assert!(world.check("engine", &payout, &POST, NOW).is_ok());
    for (part, operation) in [
        ("engine", &SUBMIT),
        ("service/accounts", &SUBMIT),
        ("people", &PARTY),
    ] {
        let found = world.check(part, &submit, operation, NOW);
        assert!(found.is_ok(), "{part} {}", operation.full_name);
    }
    for (part, operation) in [("service/cards", &SUBMIT), ("people", &SUBMIT)] {
        let found = world.check(part, &submit, operation, NOW);
        assert_eq!(refused(found), PassFault::Operation, "{part}");
    }
}

// Verifies: ARC-087, ARC-004.
#[test]
fn a_change_below_a_pass_needs_a_line_of_the_register_or_the_words_of_its_document() {
    let world = World::new();
    let pass = |name: &str| world.pass(&Make::of(name, &world.phone));
    // What the engine books by its own steps is not done under the pass: neither an approval
    // that the step asks for nor the call table opens it.
    for operation in [&POST, &BARE, &OPEN_ACCOUNT] {
        let found = world.check("engine", &pass("movement.Submit"), operation, NOW);
        assert_eq!(refused(found), PassFault::Operation);
    }
    // Through a second module to a third: only what a line names, for the operation it names.
    let goal = pass("savings.CreateGoal");
    assert!(world.check("engine", &goal, &OPEN_ACCOUNT, NOW).is_ok());
    let found = world.check("engine", &goal, &POST, NOW);
    assert_eq!(refused(found), PassFault::Operation);
    for name in [
        "savings.PrepareContribution",
        "transfer.Create",
        "wallet.Close",
    ] {
        let found = world.check("engine", &pass(name), &OPEN_ACCOUNT, NOW);
        assert_eq!(refused(found), PassFault::Operation, "{name}");
    }
    let own = world.pass(&Make::of("merchant.EndPayoutAccount", &world.phone));
    assert!(world.check("engine", &own, &END, NOW).is_ok());
    // Another operation of the same module, another module, and its own name.
    for name in [
        "merchant.SetPayoutAccount",
        "agent.EndPayoutAccount",
        "movement.Submit",
        "settlement.EndPayoutAccount",
        "settlement.ListBatches",
    ] {
        let other = world.pass(&Make::of(name, &world.phone));
        let found = world.check("engine", &other, &END, NOW);
        assert_eq!(refused(found), PassFault::Operation, "{name}");
    }
}

// Verifies: ARC-087, PRF-016.
#[test]
fn the_edge_takes_only_the_operation_of_the_pass() {
    let world = World::new();
    let submit = world.pass(&Make::of("movement.Submit", &world.phone));
    assert!(world.check("api", &submit, &SUBMIT, NOW).is_ok());
    let found = world.check("api", &submit, &POST, NOW);
    assert_eq!(refused(found), PassFault::Operation);
    let found = world.check("callback", &submit, &SUBMIT, NOW);
    assert_eq!(refused(found), PassFault::Operation);
}

// Verifies: PRF-016.
#[test]
fn a_pass_lives_60_seconds_and_does_not_come_from_the_future() {
    let world = World::new();
    let pass = world.pass(&Make::of("movement.Submit", &world.phone));
    let at_edge = |now| world.check("engine", &pass, &SUBMIT, now).map(|_| ());
    assert_eq!(at_edge(NOW + 60_000), Ok(()));
    assert_eq!(at_edge(NOW + 60_001), Err(PassFault::Time));
    assert_eq!(at_edge(NOW + 61_000), Err(PassFault::Time));
    assert_eq!(at_edge(NOW - 1_000), Ok(()));
    assert_eq!(at_edge(NOW - 1_001), Err(PassFault::Time));
}

// Verifies: ARC-087, PRF-016.
#[test]
fn another_phone_person_cell_or_session_is_refused() {
    let mut world = World::new();
    let thief = Signer::new();
    // The token of the person, signed with a phone that is not theirs.
    let pass = world.pass(&Make::of("movement.Submit", &world.phone));
    let stolen = String::from_utf8(pass.clone()).unwrap();
    let signed = stolen.split(r#""sig":""#).nth(1).unwrap();
    let signed = signed.split('"').next().unwrap();
    let forged = stolen.replace(signed, &b64(&thief.sign(b"anything")));
    let found = world.check("engine", forged.as_bytes(), &SUBMIT, NOW);
    assert_eq!(refused(found), PassFault::Signature);
    // The key of another person beside a good pass, and a pass that the other signed with
    // the own key beside the token of this person.
    let other = thief.public();
    let mut beside = Make::of("movement.Submit", &world.phone);
    beside.shown = Some(&other);
    let found = world.check("engine", &world.pass(&beside), &SUBMIT, NOW);
    assert_eq!(refused(found), PassFault::Signature);
    let own = b64(&world.phone.public());
    let swapped = stolen.replace(&own, &b64(&other));
    let signed_bytes = kit_request::signed_bytes(
        &member(&stolen, "token"),
        "movement.Submit",
        &member(&stolen, "bh"),
        &member(&stolen, "iat"),
        &member(&stolen, "nonce"),
    )
    .unwrap();
    let swapped = swapped.replace(signed, &b64(&thief.sign(&signed_bytes)));
    let found = world.check("engine", swapped.as_bytes(), &SUBMIT, NOW);
    assert_eq!(refused(found), PassFault::Signature);
    // Another curve or form: a point that is not on the curve, a compressed key, a longer one.
    let mut off = world.phone.public();
    off[64] ^= 1;
    let mut compressed = world.phone.public()[..33].to_vec();
    compressed[0] = 2;
    for (shown, fault) in [
        (off, PassFault::Signature),
        (compressed, PassFault::Form),
        ([4; 97].to_vec(), PassFault::Form),
    ] {
        let mut wrong = Make::of("movement.Submit", &world.phone);
        wrong.shown = Some(&shown);
        let found = world.check("engine", &world.pass(&wrong), &SUBMIT, NOW);
        assert_eq!(refused(found), fault);
    }
    let without = stolen.replace(&format!(r#","key":"{own}""#), "");
    let found = world.check("engine", without.as_bytes(), &SUBMIT, NOW);
    assert_eq!(refused(found), PassFault::Signature);
    // A key that has ended.
    world
        .ended
        .insert(*thumbprint(&world.phone.public()).as_bytes());
    let found = world.check("engine", &pass, &SUBMIT, NOW);
    assert_eq!(refused(found), PassFault::Signature);
    world.ended.clear();
    // A token of another cell.
    let mut elsewhere = Make::of("movement.Submit", &world.phone);
    elsewhere.cell = Some(World::new_cell());
    let found = world.check("engine", &world.pass(&elsewhere), &SUBMIT, NOW);
    assert_eq!(refused(found), PassFault::Token);
    for state in [SessionState::Ended, SessionState::Unknown] {
        world.state = state;
        let found = world.check("engine", &pass, &SUBMIT, NOW);
        assert_eq!(refused(found), PassFault::Session, "{state:?}");
    }
}

// Verifies: PRF-016, SCR-050.
#[test]
fn a_pass_has_one_form() {
    let world = World::new();
    let pass = String::from_utf8(world.pass(&Make::of("movement.Submit", &world.phone))).unwrap();
    let unsigned = {
        let (before, after) = pass.split_once(r#","sig":""#).unwrap();
        let (_, rest) = after.split_once('"').unwrap();
        format!("{before}{rest}")
    };
    let found = world.check("engine", unsigned.as_bytes(), &SUBMIT, NOW);
    assert_eq!(refused(found), PassFault::Signature);
    for wrong in [
        pass.replacen('{', r#"{"a":"b","#, 1),
        pass.replacen('{', "{ ", 1),
        pass.replacen("\"op\"", "\"oq\"", 1),
        "[]".to_owned(),
        "x".repeat(20_000),
    ] {
        let found = world.check("engine", wrong.as_bytes(), &SUBMIT, NOW);
        assert_eq!(refused(found), PassFault::Form);
    }
}

// Verifies: ARC-087.
#[test]
fn the_channel_of_the_edge_must_be_that_of_the_token() {
    let world = World::new();
    let pass = world.pass(&Make::of("movement.Submit", &world.phone));
    let setup = world.setup("engine");
    let checker = Checker {
        setup: &setup,
        keys: &world.keys,
        registers: &world,
    };
    let mut received = Received {
        pass: &pass,
        operation: &SUBMIT,
        content: CONTENT,
        edge: Some(Channel::Business),
        assertion: None,
    };
    let found = checker.check(&received, at(NOW));
    assert_eq!(refused(found), PassFault::Channel);
    received.edge = Some(Channel::App);
    assert!(checker.check(&received, at(NOW)).is_ok());
}

// Verifies: ARC-087, PRF-016.
#[test]
fn on_ussd_the_assertion_of_the_platform_covers_the_pass() {
    let world = World::new();
    let mut make = Make::of("movement.Submit", &world.phone);
    make.channel = Line::Ussd;
    let pass = world.pass(&make);
    let text = String::from_utf8(pass.clone()).unwrap();
    let member = |name: &str| {
        let after = text.split(&format!("\"{name}\":\"")).nth(1).unwrap();
        after.split('"').next().unwrap().to_owned()
    };
    let signed = kit_request::signed_bytes(
        &member("token"),
        &member("op"),
        &member("bh"),
        &member("iat"),
        &member("nonce"),
    )
    .unwrap();
    let good = b64(proofs::Hash::of(&signed).as_bytes());
    let setup = world.setup("engine");
    let checker = Checker {
        setup: &setup,
        keys: &world.keys,
        registers: &world,
    };
    for (assertion, fits) in [(None, false), (Some("other"), false), (Some(&*good), true)] {
        let received = Received {
            pass: &pass,
            operation: &SUBMIT,
            content: CONTENT,
            edge: None,
            assertion,
        };
        assert_eq!(
            checker.check(&received, at(NOW)).is_ok(),
            fits,
            "{assertion:?}"
        );
    }
    // A key beside a pass of USSD has no place there.
    let shown = format!(r#","key":"{}","nonce""#, b64(&world.phone.public()));
    let with_key = text.replace(r#","nonce""#, &shown);
    let received = Received {
        pass: with_key.as_bytes(),
        operation: &SUBMIT,
        content: CONTENT,
        edge: None,
        assertion: Some(&good),
    };
    assert_eq!(
        refused(checker.check(&received, at(NOW))),
        PassFault::Assertion
    );
    // A menu without PIN signs nobody in.
    make.way = SignInWay::None;
    let pass = world.pass(&make);
    let received = Received {
        pass: &pass,
        operation: &SUBMIT,
        content: CONTENT,
        edge: None,
        assertion: Some("none"),
    };
    assert_eq!(
        refused(checker.check(&received, at(NOW))),
        PassFault::Assertion
    );
}

const BY_STAFF: &[Access] = &[Access::new(Caller::Staff, &[Approval::Session])];
static CONFIRM_PERSON: Operation = op("identity.ConfirmPerson", Effect::Acts, BY_STAFF);
const OWN: &[Access] = &[Access::new(Caller::Customer, &[Approval::None])];
static BLOCK: Operation = op("identity.BlockAccess", Effect::Acts, OWN);
static SIGN_OUT: Operation = op("identity.SignOut", Effect::Acts, OWN);
const OPEN: &[Access] = &[Access::new(Caller::Public, &[Approval::None])];
static COMPLETE: Operation = op("identity.CompleteSignIn", Effect::Acts, OPEN);
static OTHER: Operation = op("identity.StartSignIn", Effect::Acts, OPEN);

// Verifies: ARC-087.
#[test]
fn a_pass_without_a_token_is_taken_for_the_block_alone() {
    let mut world = World::new();
    let pass = |name: &str| keyed_pass("", name, CONTENT, NOW, 1, &world.phone).into_bytes();
    let block = pass("identity.BlockAccess");
    for part in ["api", "identity"] {
        let passed = world.check(part, &block, &BLOCK, NOW).unwrap();
        assert_eq!((passed.party(), passed.session()), (None, None));
        let held = passed.person([], at(NOW)).unwrap();
        assert_eq!(held.party(), None);
        let print = passed.person([], at(NOW)).unwrap().blocking_key().cloned();
        assert!(print.is_some() && held.browser_key().is_none());
        assert_eq!(Some(held.name()), print.map(|key| key.as_str().to_owned()));
        // No module brings it, and it is never a sign-in.
        let module =
            kit_contract::Principal::module(world.cell, Module::Trust, "identity.BlockAccess");
        if let Some(module) = module {
            assert!(passed.on_behalf(module, [], at(NOW)).is_err());
        }
    }
    let found = world.check("identity", &pass("identity.SignOut"), &SIGN_OUT, NOW);
    assert_eq!(refused(found), PassFault::Token);
    let found = world.check("identity", &block, &SIGN_OUT, NOW);
    assert_eq!(refused(found), PassFault::Operation);
    let found = world.check("engine", &pass("movement.Submit"), &SUBMIT, NOW);
    assert_eq!(refused(found), PassFault::Token);
    let found = world.check("identity", &block, &BLOCK, NOW + 61_000);
    assert_eq!(refused(found), PassFault::Time);
    world
        .ended
        .insert(*thumbprint(&world.phone.public()).as_bytes());
    let found = world.check("identity", &block, &BLOCK, NOW);
    assert_eq!(refused(found), PassFault::Signature);
}

// Verifies: ARC-087, IDN-025.
#[test]
fn a_browser_key_alone_ends_a_scanned_sign_in_and_nothing_else() {
    let world = World::new();
    let browser = Signer::new();
    let name = "identity.CompleteSignIn";
    let pass = keyed_pass("", name, CONTENT, NOW, 1, &browser).into_bytes();
    let passed = world.check("identity", &pass, &COMPLETE, NOW).unwrap();
    assert_eq!((passed.party(), passed.session()), (None, None));
    let held = passed.person([], at(NOW)).unwrap();
    let mut print = String::new();
    for byte in thumbprint(&browser.public()).as_bytes() {
        write!(print, "{byte:02x}").unwrap();
    }
    assert_eq!(
        held.browser_key().map(kit_contract::Hash::as_str),
        Some(print.as_str())
    );
    assert!(held.blocking_key().is_none());
    let other = keyed_pass("", "identity.StartSignIn", CONTENT, NOW, 1, &browser);
    let found = world.check("identity", other.as_bytes(), &OTHER, NOW);
    assert_eq!(refused(found), PassFault::Token);
}

// Verifies: ARC-087.
#[test]
fn the_pass_of_a_browser_is_told_and_that_of_a_phone_is_not() {
    let world = World::new();
    let phone = world.pass(&Make::of("movement.Submit", &world.phone));
    let passed = world.check("engine", &phone, &SUBMIT, NOW).unwrap();
    assert!(!passed.by_browser());
    assert!(passed.person([], at(NOW)).unwrap().browser_key().is_none());
    let mut company = Make::of("movement.Submit", &world.phone);
    company.channel = Line::Business;
    let passed = world
        .check("engine", &world.pass(&company), &SUBMIT, NOW)
        .unwrap();
    assert!(passed.by_browser());
    let person = passed.person([], at(NOW)).unwrap();
    assert!(person.browser_key().is_some() && person.blocking_key().is_none());
    assert_eq!(person.staff_signatures(), []);
}

// Verifies: ARC-087, ARC-004.
#[test]
fn a_pass_of_staff_leads_below_only_by_a_line_of_the_register() {
    let world = World::new();
    let browser = Signer::new();
    let approve = world.staff_pass("ops.ApproveAction", &browser, NOW, 1);
    let passed = world
        .check("identity", approve.as_bytes(), &CONFIRM_PERSON, NOW)
        .unwrap();
    assert!(passed.by_browser());
    let found = world.check("engine", approve.as_bytes(), &QUOTE, NOW);
    assert_eq!(refused(found), PassFault::Operation);
    let other = world.staff_pass("ops.Search", &browser, NOW, 2);
    let found = world.check("identity", other.as_bytes(), &CONFIRM_PERSON, NOW);
    assert_eq!(refused(found), PassFault::Operation);
}

// Verifies: PRF-008, ARC-087. Example: PRF-008/a.
#[test]
fn two_staff_signatures_are_of_two_keys_over_one_content() {
    let later = NOW + 60_000;
    let one = |credential, complete: &[u8]| {
        staff_signature("identity.ConfirmPerson", complete, credential, later)
    };
    let read = |header: &str, operation| staff_signatures(header, operation, at(NOW));
    let good = format!("{},{}", one(1, b"all"), one(2, b"all"));
    let both = read(&good, &CONFIRM_PERSON).unwrap();
    assert_eq!(both.len(), 2);
    let (first, second) = (both.first().unwrap(), both.last().unwrap());
    assert_eq!(first.digest, *proofs::Hash::of(b"all").as_bytes());
    assert_eq!(first.content, second.content);
    assert_ne!(first.credential, second.credential);
    assert!(!format!("{first:?}").contains("all"));
    // One alone is one person: whether that is enough, its class says.
    let alone = read(&one(1, b"all"), &CONFIRM_PERSON).unwrap();
    assert_eq!(alone.len(), 1);
    assert!(read(&one(1, b"all"), &BLOCK).is_err());
    let wrong = [
        ("nothing", String::new()),
        ("one and nothing", format!("{},", one(1, b"all"))),
        (
            "one key twice",
            format!("{},{}", one(1, b"all"), one(1, b"all")),
        ),
        (
            "another digest",
            format!("{},{}", one(1, b"all"), one(2, b"less")),
        ),
        ("three", format!("{good},{}", one(3, b"all"))),
        (
            "over",
            format!(
                "{},{}",
                staff_signature("identity.ConfirmPerson", b"all", 1, NOW),
                staff_signature("identity.ConfirmPerson", b"all", 2, NOW)
            ),
        ),
    ];
    for (case, header) in &wrong {
        let found = read(header, &CONFIRM_PERSON).err();
        assert_eq!(found, Some(PassFault::Signatures), "{case}");
    }
    // The challenge of one signature belongs to its content: it cannot be moved to another.
    let mut moved: Vec<String> = one(2, b"all").split(';').map(str::to_owned).collect();
    moved[4] = one(2, b"less").split(';').nth(4).unwrap().to_owned();
    let header = format!("{},{}", one(1, b"all"), moved.join(";"));
    assert!(read(&header, &CONFIRM_PERSON).is_err());
    // Signed for another operation.
    assert!(read(&good, &BLOCK).is_err());
}

/// The header member at this place, replaced.
fn with_member(signature: &str, place: usize, value: &str) -> String {
    let mut members: Vec<&str> = signature.split(';').collect();
    members[place] = value;
    members.join(";")
}

// Verifies: PRF-008, ARC-087. One key under two nonces, and one nonce under two keys, are each
// refused by themselves.
#[test]
fn a_key_or_a_nonce_that_comes_twice_is_refused() {
    let one =
        |credential| staff_signature("identity.ConfirmPerson", b"all", credential, NOW + 60_000);
    let (first, second) = (one(1), one(2));
    let read = |second: &str| {
        staff_signatures(&format!("{first},{second}"), &CONFIRM_PERSON, at(NOW)).err()
    };
    assert_eq!(read(&second), None);
    let same_key = with_member(&second, 2, first.split(';').nth(2).unwrap());
    assert_eq!(read(&same_key), Some(PassFault::Signatures), "one key");
    let same_nonce = with_member(&first, 2, second.split(';').nth(2).unwrap());
    assert_eq!(read(&same_nonce), Some(PassFault::Signatures), "one nonce");
}

// Verifies: PRF-008. The signed times hold to the millisecond, and a header has a longest size.
#[test]
fn staff_signatures_hold_in_their_time_and_size_alone() {
    let end = NOW + 60_000;
    let one = |credential| staff_signature("identity.ConfirmPerson", b"all", credential, end);
    let header = format!("{},{}", one(1), one(2));
    for (when, holds) in [
        (end - 61_001, false),
        (end - 61_000, true),
        (end - 1, true),
        (end, false),
    ] {
        let found = staff_signatures(&header, &CONFIRM_PERSON, at(when));
        assert_eq!(found.is_ok(), holds, "{when}");
    }
    let sized = |size: usize| {
        let bare = format!("{},{}", one(1), with_member(&one(2), 5, ""));
        // So many letters carry whole bytes only if one more than a multiple of four is avoided.
        let first = (2..5).find(|n| (size - bare.len() + 94 - n) % 4 == 2 + size % 2);
        let first = with_member(&one(1), 5, &"A".repeat(first.unwrap()));
        let bare = format!("{first},{}", with_member(&one(2), 5, ""));
        format!("{bare}{}", "A".repeat(size - bare.len()))
    };
    for (size, holds) in [(48 * 1024, true), (48 * 1024 + 1, false)] {
        let header = sized(size);
        assert_eq!(header.len(), size);
        let found = staff_signatures(&header, &CONFIRM_PERSON, at(NOW));
        assert_eq!(found.is_ok(), holds, "{size}");
    }
}

struct Submit;

impl Declared for Submit {
    const OPERATION: &'static Operation = &SUBMIT;
    type Request = kit_contract::shared::queue::PutResponse;
    type Answer = kit_contract::shared::queue::PutResponse;
}

fn call(principal: kit_contract::Principal) -> Call {
    let key = kit_contract::UuidText::parse("018f2c6e-0000-7000-8000-000000000001").unwrap();
    Call::new(principal, at(NOW + 5_000)).with_key(key)
}

// Verifies: ARC-087. Example: ARC-087/a.
#[test]
fn a_module_acts_for_a_person_only_with_the_pass() {
    let world = World::new();
    let pass = world.pass(&Make::of("movement.Submit", &world.phone));
    let passed = world.check("engine", &pass, &SUBMIT, NOW).unwrap();
    let module = || {
        let purpose = "transfer.ListPayees";
        kit_contract::Principal::module(world.cell, Module::Transfers, purpose).unwrap()
    };
    let without = Admitted::<Submit>::check(&call(module()));
    assert_eq!(without.err(), Some(GeneralError::NotAuthenticated));
    let behalf = passed.on_behalf(module(), [], at(NOW)).unwrap();
    assert_eq!(behalf.party(), Some(world.party));
    assert_eq!(behalf.person_role(), Some(Caller::Customer));
    let admitted = Admitted::<Submit>::check(&call(behalf)).unwrap();
    assert!(
        admitted
            .scope()
            .unwrap()
            .principal
            .contains(&world.party.to_string())
    );
    // The pass is not kept for a later call.
    let later = passed.on_behalf(module(), [], at(NOW + 60_001));
    assert_eq!(later.err(), Some(PassFault::Time));
}

impl World {
    fn new_cell() -> kit_ids::CellId {
        let clock = kit_ids::FixedClock::new(at(NOW));
        kit_ids::CellId::new(&clock, &kit_ids::SeededRandom::new(99))
    }
}

// Verifies: IDN-050.
#[test]
fn a_session_token_lives_five_minutes_and_needs_the_pass_of_its_key() {
    let world = World::new();
    // Without the signature of the key that the token names it opens nothing.
    let pass = world.pass(&Make::of("movement.Submit", &world.phone));
    let text = String::from_utf8(pass).unwrap();
    let signature = text.split(r#","sig":""#).nth(1).unwrap();
    let signature = signature.split('"').next().unwrap();
    let bare = text.replace(&format!(r#","sig":"{signature}""#), "");
    let found = world.check("engine", bare.as_bytes(), &SUBMIT, NOW);
    assert_eq!(refused(found), PassFault::Signature);
    // The token made now opens within its five minutes and not after them, whenever the pass is
    // signed.
    let token = world.token(&Make::of("movement.Submit", &world.phone));
    let at_time = |made| {
        let op = "movement.Submit";
        let pass = keyed_pass(&token, op, CONTENT, made, 2, &world.phone);
        world.check("engine", pass.as_bytes(), &SUBMIT, made)
    };
    assert!(at_time(NOW + 200_000).is_ok());
    assert_eq!(refused(at_time(NOW + 311_000)), PassFault::Token);
}
