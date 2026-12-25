// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The masked name behind a shown code (W-0022, P1 9).

use identity::{GetCodeOwnerRequest, op};
use kit_contract::testing::{Ask, Less, STAFF};
use kit_contract::{Admitted, Approval, Caller, Code, Declared as _, Halt, Token};
use kit_ids::StaffId;

use crate::phone::{begin, trusted};
use crate::recovery::by_person;
use crate::recovery_person::{confirm_code, shown_code};
use crate::recovery_pin::{PinDouble, Recovering, recovering};
use crate::world::World;
use identity::{IdentityRecoveryCase, Settings};

struct Named;

impl kit_class::Purpose for Named {
    fn name(&self) -> &'static str {
        "test"
    }
}

fn staff() -> Ask {
    Ask::new(op::GetCodeOwner::OPERATION, Caller::Staff).unwrap()
}

async fn owner(world: &World<PinDouble>, code: &Token) -> String {
    let key = kit_contract::UuidText::parse(&format!(
        "00000000-0000-4000-8000-{:012}",
        world.now().unix_millis() % 1_000_000_000_000
    ))
    .unwrap();
    let call = staff().call().unwrap().with_key(key);
    let admitted = Admitted::<op::GetCodeOwner>::check(&call).unwrap();
    let request = GetCodeOwnerRequest {
        code: code.clone(),
        reason_code: Code::parse("at_the_counter").unwrap(),
    };
    let mut context = world.context();
    let done = world
        .sign_in
        .get_code_owner(&mut context, &admitted, request)
        .await;
    match done {
        Ok(answer) => answer.masked_name.reveal_for(&Named).clone(),
        Err(Halt::Module(error)) => format!("{error:?}"),
        Err(other) => format!("{other:?}"),
    }
}

fn views(world: &World<PinDouble>) -> String {
    world.db.ask("SELECT count(*) FROM identity.code_view")
}

// Verifies: IDN-106.
#[test]
fn only_staff_with_the_right_and_a_reason_may_ask() {
    for call in [
        staff().without(Less::Right).call(),
        staff().showing(&[Approval::Permission]).call(),
    ] {
        assert!(Admitted::<op::GetCodeOwner>::check(&call.unwrap()).is_err());
    }
    for caller in [
        Caller::Customer,
        Caller::Agent,
        Caller::System,
        Caller::Public,
    ] {
        assert!(Ask::new(op::GetCodeOwner::OPERATION, caller).is_none());
    }
}

// Verifies: IDN-106, STF-015.
#[tokio::test(flavor = "multi_thread")]
async fn a_shown_code_tells_the_masked_name_once_recorded_and_stays_unused() {
    let Recovering { world, .. } = recovering(Settings::default()).await;
    let _phone = trusted(&world);
    let (session, _) = begin(&world).await;
    by_person(&world, IdentityRecoveryCase::ForgottenPin, session)
        .await
        .unwrap();
    let code = shown_code(&world, session).await;
    let unknown = Token::parse("0000000000").unwrap();
    assert_eq!(
        owner(&world, &unknown).await,
        "WLT-1424 PERSON_CODE_INVALID"
    );
    let me = StaffId::parse(STAFF).unwrap();
    *world.answers.related.lock().unwrap() = Some(vec![me]);
    assert_eq!(owner(&world, &code).await, "WLT-1423 SAME_PERSON");
    *world.answers.related.lock().unwrap() = None;
    assert_eq!(owner(&world, &code).await, "WLT-1423 SAME_PERSON");
    assert_eq!(views(&world), "0");
    *world.answers.related.lock().unwrap() = Some(Vec::new());
    assert_eq!(owner(&world, &code).await, "A*** B***");
    assert_eq!(views(&world), "1");
    for change in [
        "UPDATE identity.code_view SET reason_code = 'other'",
        "DELETE FROM identity.code_view",
    ] {
        assert!(world.attempt(change).is_err(), "{change}");
    }
    // The code still counts for the confirmation, and then tells nothing more.
    confirm_code(&world, &code).await.unwrap();
    assert_eq!(owner(&world, &code).await, "WLT-1424 PERSON_CODE_INVALID");
    assert_eq!(views(&world), "1");
}

// Verifies: IDN-131.
#[tokio::test(flavor = "multi_thread")]
async fn a_forbidden_way_is_neither_offered_nor_accepted() {
    // No first access is left without a document.
    let document = identity::check_factors(&["document".to_owned()]);
    assert_eq!(document, Err("recovery"));
    let forbidden = identity::check_factors(&["branch".to_owned()]).unwrap();
    let settings = Settings {
        factors_forbidden: forbidden,
        ..Settings::default()
    };
    let Recovering { world, .. } = recovering(settings).await;
    let _phone = trusted(&world);
    let (session, _) = begin(&world).await;
    let found = by_person(&world, IdentityRecoveryCase::ForgottenPin, session)
        .await
        .unwrap();
    let offered = found.sets.iter().flat_map(|set| &set.missing);
    let asked: Vec<_> = offered.map(|kind| kind.code()).collect();
    assert_ne!(asked.len(), 0);
    assert!(
        !asked.contains(&"branch") && !asked.contains(&"agent"),
        "{asked:?}"
    );
    let code = shown_code(&world, session).await;
    let refused = confirm_code(&world, &code).await;
    assert!(
        refused.is_err(),
        "a confirmation in a branch is not accepted"
    );
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM identity.recovery_confirmation"),
        "0"
    );
}
