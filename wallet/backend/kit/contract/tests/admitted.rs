// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the check of a declaration refuses, and what an admitted call gives.

#![allow(clippy::unwrap_used)]
#![allow(
    clippy::disallowed_methods,
    reason = "a test may build evidence that no program can"
)]

use std::collections::BTreeSet;

use kit_contract::testing::{Ask, Less, admitted};
use kit_contract::{
    Access, Admitted, Approval, Assurance, Call, Caller, Channel, Declared, Effect, Evidence,
    Heavier, Module, Operation, Principal,
};
use kit_errors::{Failure, GeneralError};
use kit_ids::CellId;

kit_contract::message! {
    /// Nothing.
    pub struct Empty {}
}

const PAY: Operation = Operation {
    name: "Pay",
    full_name: "note.Pay",
    effect: Effect::Acts,
    access: &[
        Access::new(Caller::Customer, &[Approval::Session]).heavier(&[Heavier {
            needs: &[Approval::ApprovePlus],
            when: "above the limit",
        }]),
        Access::new(Caller::Business, &[Approval::Approve]),
        Access::new(Caller::Staff, &[Approval::Permission, Approval::Reason]).heavier(&[Heavier {
            needs: &[Approval::FourEyes, Approval::Reason],
            when: "to dismiss",
        }]),
        Access::modules(&[Module::Movement, Module::Savings], &[Approval::None]),
        Access::new(Caller::Connector, &[Approval::None]).connectors(&["core"]),
    ],
    permissions: &[
        "wallet.note.pay",
        "wallet.note.approve",
        "company.pay",
        "company.owner",
    ],
    feature: "notes",
    assurance: Assurance::Al2,
    steps: &["pay"],
    acts: &["payment", "change:note:text"],
    confirmation: "",
    part: "",
    takes_id: false,
};

const HANDED: Operation = Operation {
    name: "Put",
    full_name: "note.Put",
    access: &[Access::modules(&[Module::Transfers], &[Approval::Approve])],
    confirmation: "confirmation",
    acts: &["mandate"],
    ..PAY
};

const OPEN: Operation = Operation {
    name: "Look",
    full_name: "note.Look",
    effect: Effect::Reads,
    access: &[Access::new(Caller::Public, &[Approval::None])],
    permissions: &[],
    acts: &[],
    feature: "",
    ..PAY
};

const OWN: Operation = Operation {
    name: "Own",
    full_name: "note.Own",
    effect: Effect::Reads,
    access: &[Access::new(Caller::Staff, &[Approval::Session])],
    permissions: &[],
    acts: &[],
    feature: "",
    ..PAY
};

/// The same form with a permission: a session alone opens nothing then.
const NAMED: Operation = Operation {
    name: "Named",
    full_name: "note.Named",
    permissions: &["wallet.note.pay"],
    ..OWN
};

macro_rules! declared {
    ($($name:ident = $operation:ident;)+) => {$(
        #[derive(Debug)]
        enum $name {}

        impl Declared for $name {
            const OPERATION: &'static Operation = &$operation;
            type Request = Empty;
            type Answer = Empty;
        }
    )+};
}

declared! { Pay = PAY; Put = HANDED; Look = OPEN; Own = OWN; Named = NAMED; }

fn check<O: Declared>(call: &Call) -> String {
    let code = |error: GeneralError| Failure::from(error).code().to_string();
    Admitted::<O>::check(call).map_or_else(code, |_| "admitted".to_owned())
}

fn ask(caller: Caller) -> Ask {
    Ask::new(&PAY, caller).unwrap()
}

// Verifies: ARC-036, ARC-091.
#[test]
fn every_declared_caller_is_admitted_and_no_other() {
    for caller in Caller::ALL {
        let named = PAY.access.iter().any(|a| a.caller == caller);
        let ask = Ask::new(&PAY, caller).unwrap_or_else(|| Ask::stranger(&PAY, caller));
        let wanted = if named { "admitted" } else { "WLT-0005" };
        assert_eq!(check::<Pay>(&ask.call().unwrap()), wanted, "{caller:?}");
    }
    for module in Module::ALL {
        let call = ask(Caller::System).from_module(*module).call().unwrap();
        let named = [Module::Movement, Module::Savings].contains(module);
        let wanted = if named { "admitted" } else { "WLT-0005" };
        assert_eq!(check::<Pay>(&call), wanted, "{module:?}");
    }
    let other = ask(Caller::Connector).from_connector("other");
    assert_eq!(check::<Pay>(&other.call().unwrap()), "WLT-0005");
}

// Verifies: ARC-036, ARC-091.
#[test]
fn whatever_a_caller_leaves_out_is_refused() {
    use Approval as A;
    for (caller, less, wanted) in [
        (Caller::Customer, Less::SignIn, "WLT-0003"),
        (Caller::Customer, Less::Device, "WLT-0015"),
        (Caller::Customer, Less::Feature, "WLT-0013"),
        (Caller::Customer, Less::Key, "WLT-0002"),
        (Caller::Business, Less::Right, "WLT-0005"),
        (Caller::Business, Less::Act, "WLT-0012"),
        (Caller::Staff, Less::Right, "WLT-0005"),
        (Caller::System, Less::Feature, "WLT-0013"),
        // The device counts only for persons.
        (Caller::Staff, Less::Device, "admitted"),
        (Caller::System, Less::Device, "admitted"),
    ] {
        let call = ask(caller).without(less).call().unwrap();
        assert_eq!(check::<Pay>(&call), wanted, "{caller:?} {less:?}");
    }
    for (caller, shown, wanted) in [
        (Caller::Business, &[A::Session][..], "WLT-0012"),
        (Caller::Business, &[A::ApprovePlus][..], "admitted"),
        (Caller::Staff, &[A::Permission][..], "WLT-0012"),
        (Caller::Staff, &[A::FourEyes, A::Reason][..], "admitted"),
    ] {
        let call = ask(caller).showing(shown).call().unwrap();
        assert_eq!(check::<Pay>(&call), wanted, "{caller:?} {shown:?}");
    }
}

// Verifies: ARC-036.
#[test]
fn one_of_several_rights_is_enough_and_the_module_learns_which() {
    for (caller, name) in [
        (Caller::Staff, "wallet.note.pay"),
        (Caller::Staff, "wallet.note.approve"),
        (Caller::Business, "company.pay"),
        (Caller::Business, "company.owner"),
    ] {
        let call = ask(caller).holding(name).call().unwrap();
        let found = Admitted::<Pay>::check(&call).unwrap();
        assert_eq!(found.held(), [name]);
        assert!(found.holds(name) && !found.holds("wallet.note.other"));
    }
    // The right of a company opens nothing for staff, and the other way round.
    for (caller, name) in [
        (Caller::Staff, "company.pay"),
        (Caller::Business, "wallet.note.pay"),
    ] {
        let call = ask(caller).holding(name).call().unwrap();
        assert_eq!(check::<Pay>(&call), "WLT-0005", "{caller:?} {name}");
    }
    let all = ask(Caller::Staff).call().unwrap();
    let all = Admitted::<Pay>::check(&all).unwrap().held();
    assert_eq!(all, ["wallet.note.pay", "wallet.note.approve"]);
    assert_eq!(admitted::<Pay>(Caller::Customer).unwrap().held(), [""; 0]);
}

// Verifies: ARC-091.
#[test]
fn the_heavier_approval_is_demanded_by_the_module() {
    use Approval as A;
    let demanded = |caller, shown: &[A], wanted: &[A]| {
        let call = ask(caller).showing(shown).call().unwrap();
        Admitted::<Pay>::check(&call).unwrap().demand(wanted)
    };
    let refused = Err(GeneralError::ApprovalRequired);
    let plus = &[A::ApprovePlus];
    assert_eq!(demanded(Caller::Customer, &[A::Session], plus), refused);
    assert_eq!(demanded(Caller::Customer, &[A::Approve], plus), refused);
    assert_eq!(demanded(Caller::Customer, plus, plus), Ok(()));
    let two = &[A::Reason, A::FourEyes];
    let one = &[A::Permission, A::Reason];
    assert_eq!(demanded(Caller::Staff, one, two), refused);
    assert_eq!(demanded(Caller::Staff, two, two), Ok(()));
    // Not declared for this caller: refused, whatever was shown.
    assert_eq!(demanded(Caller::Business, plus, plus), refused);
    assert_eq!(demanded(Caller::System, &[A::None], plus), refused);
}

// Verifies: ARC-091.
#[test]
fn an_approval_counts_only_for_the_acts_of_the_operation() {
    assert!(PAY.accepts("payment_send") && PAY.accepts("change:note:text"));
    for act in ["mandate", "change", "change:note:amount", ""] {
        assert!(!PAY.accepts(act), "{act}");
    }
    assert!(HANDED.accepts("mandate") && !HANDED.accepts("payment_send"));
}

// Verifies: ARC-036, ARC-091.
#[test]
fn a_module_hands_on_the_confirmation_of_a_person() {
    let ask = Ask::new(&HANDED, Caller::System).unwrap();
    let found = Admitted::<Put>::check(&ask.call().unwrap()).unwrap();
    assert!(matches!(found.evidence(), Evidence::HandedOn(..)));
    assert_eq!(found.principal().calling_module(), Some(Module::Transfers));
    assert_eq!(found.principal().party(), None);
    let without = ask.clone().showing(&[Approval::None]).call().unwrap();
    assert_eq!(check::<Put>(&without), "WLT-0012");
    let other = ask.without(Less::Act).call().unwrap();
    assert_eq!(check::<Put>(&other), "WLT-0012");
}

// Verifies: ARC-036.
#[test]
fn an_operation_for_the_public_learns_nothing_of_who_asks() {
    for ask in [
        Ask::new(&OPEN, Caller::Public).unwrap(),
        Ask::stranger(&OPEN, Caller::Customer),
    ] {
        let found = Admitted::<Look>::check(&ask.call().unwrap()).unwrap();
        let principal = found.principal();
        assert_eq!((principal.party(), principal.name()), (None, String::new()));
        assert_eq!(principal.caller(), Caller::Public);
        assert_eq!(found.evidence(), &Evidence::Nothing);
    }
    for caller in [Caller::Staff, Caller::System, Caller::Connector] {
        let call = Ask::stranger(&OPEN, caller).call().unwrap();
        assert_eq!(check::<Look>(&call), "WLT-0005", "{caller:?}");
    }
}

// Verifies: ARC-088.
#[test]
fn a_module_states_a_registered_purpose_of_its_own() {
    let cell = CellId::parse("cel_01jv000000e00800000000000c").unwrap();
    let wallets = Principal::module(cell, Module::Wallets, "wallet.CloseAll").unwrap();
    assert_eq!(wallets.purpose(), Some("wallet.CloseAll"));
    assert_eq!(wallets.channel(), Channel::System);
    for purpose in ["", "ledger.Post", "wallet.closeAll", "maintenance"] {
        let stranger = Principal::module(cell, Module::Wallets, purpose);
        assert!(stranger.is_none(), "{purpose}");
    }
    assert!(Principal::nobody(cell, Channel::App, Caller::System).is_none());
    assert_eq!(Module::named("wallets"), Some(Module::Wallets));
    assert_eq!(Module::named("stranger"), None);
    assert!(Module::Wallets.may_call().contains(&Module::Ledger));
    assert_eq!(Module::Ledger.may_call(), []);
}

// Verifies: ARC-055.
#[test]
fn a_key_belongs_to_one_caller_and_one_operation() {
    let scope = |ask: Ask| {
        let call = ask.call().unwrap();
        Admitted::<Pay>::check(&call).unwrap().scope().unwrap()
    };
    let all = [
        scope(ask(Caller::Customer)),
        scope(ask(Caller::Customer).another()),
        scope(ask(Caller::Business)),
        scope(ask(Caller::Staff)),
        scope(ask(Caller::System)),
        scope(ask(Caller::System).from_module(Module::Savings)),
        scope(ask(Caller::Connector)),
    ];
    let different: BTreeSet<_> = all.iter().collect();
    assert_eq!(different.len(), all.len());
    assert_eq!(scope(ask(Caller::Staff)), scope(ask(Caller::Staff)));
}

// Verifies: ARC-071.
#[test]
fn the_reason_of_a_signature_is_not_shown_and_the_second_needs_another_person() {
    let call = ask(Caller::Staff).call().unwrap();
    let signed = call.principal().evidence().signed().unwrap();
    assert!(signed.reason().is_some());
    assert!(!format!("{call:?}").contains("a reason"));
    assert!(signed.clone().proven_twice(signed.staff()).is_none());
}

// Verifies: ARC-036.
#[test]
fn a_signed_in_person_of_the_staff_needs_no_permission_only_where_none_is_named() {
    let own = |ask: Ask| check::<Own>(&ask.call().unwrap());
    let ask = Ask::new(&OWN, Caller::Staff).unwrap();
    assert_eq!(own(ask.clone()), "admitted");
    assert_eq!(own(ask.without(Less::Right)), "admitted");
    for stranger in [Caller::Customer, Caller::Public] {
        assert_eq!(own(Ask::stranger(&OWN, stranger)), "WLT-0005");
    }
    let named = Ask::new(&NAMED, Caller::Staff).unwrap();
    let less = named.without(Less::Right).call().unwrap();
    assert_eq!(check::<Named>(&less), "WLT-0005");
}

/// Staff and a business with names that only widen the answer.
const WIDER: Operation = Operation {
    name: "Wider",
    full_name: "note.Wider",
    access: &[
        Access::new(Caller::Staff, &[Approval::Permission]).widening(&["wallet.note.secret"]),
        Access::new(Caller::Business, &[Approval::Approve]).widening(&["company.all"]),
        Access::new(Caller::Customer, &[Approval::Session]),
    ],
    ..PAY
};

declared! { Wider = WIDER; }

// Verifies: ARC-036, ARC-091.
#[test]
fn a_widening_permission_opens_nothing_and_counts_only_where_it_is_declared_and_signed() {
    let request = |caller| Ask::new(&WIDER, caller).unwrap();
    for (caller, own, wider) in [
        (Caller::Staff, "wallet.note.pay", "wallet.note.secret"),
        (Caller::Business, "company.pay", "company.all"),
    ] {
        // Without it the operation works and answers less.
        let call = request(caller).holding(own).call().unwrap();
        let found = Admitted::<Wider>::check(&call).unwrap();
        assert_eq!((found.widened(), found.holds(wider)), (vec![], false));
        // Signed besides an admitting one, it is handed on.
        let call = request(caller).holding(own).holding_also(wider);
        let found = Admitted::<Wider>::check(&call.call().unwrap()).unwrap();
        assert_eq!(found.widened(), [wider]);
        assert!(found.holds(wider) && found.held() == [own]);
        // Alone it opens nothing.
        let alone = request(caller).holding(wider).holding_also(wider);
        assert_eq!(
            check::<Wider>(&alone.call().unwrap()),
            "WLT-0005",
            "{caller:?}"
        );
        // Signed for an operation that does not declare it, it is not there.
        let call = ask(caller).holding(own).holding_also(wider);
        let found = Admitted::<Pay>::check(&call.call().unwrap()).unwrap();
        assert_eq!((found.widened(), found.holds(wider)), (vec![], false));
    }
    // The row of another caller widens nothing for this one.
    let call = request(Caller::Customer).holding_also("wallet.note.secret");
    let found = Admitted::<Wider>::check(&call.call().unwrap()).unwrap();
    assert_eq!(found.widened(), [""; 0]);
}
