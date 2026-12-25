// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Declared relatives, old lists and a right that ends while a change is open.

use kit_contract::{Code, EntityRef};
use kit_ids::{PartyId, SeededRandom, StaffId};
use staff::{
    ConfirmRelativeRequest, DeclareRelativeRequest, EndAssignmentRequest, GetChangeRequest, Loaded,
    PrepareChangeRequest, StaffChangeClass, op,
};

use crate::flow::{CONSOLE, as_owner, newest, open, refused_with, row, sign_at};
use crate::rights::{object, prepare, prepared, seen, settlers};
use crate::world::{PORTAL, World, change, uuid, why};

async fn declare(world: &World, who: StaffId, party: PartyId) -> Result<bool, String> {
    let admitted = world.by::<op::DeclareRelative>(who, None);
    let request = DeclareRelativeRequest { party_id: party };
    let done = change!(world, declare_relative, admitted, request);
    done.map(|answer| answer.confirmed)
        .map_err(|failed| format!("{failed:?}"))
}

async fn confirm(
    world: &World,
    who: StaffId,
    (person_id, party_id): (StaffId, PartyId),
) -> Result<bool, String> {
    let admitted = world.by::<op::ConfirmRelative>(who, None);
    let request = ConfirmRelativeRequest {
        person_id,
        party_id,
    };
    let done = change!(world, confirm_relative, admitted, request);
    done.map(|answer| answer.confirmed)
        .map_err(|failed| format!("{failed:?}"))
}

async fn looked_at(world: &World, who: StaffId, change: kit_ids::StaffChangeId) -> bool {
    use staff::StaffApi as _;
    let admitted = world.by::<op::GetChange>(who, None);
    let module = std::sync::Arc::new(world.module.clone());
    let mut context = world.context();
    let request = GetChangeRequest { change_id: change };
    module
        .get_change(&mut context, &admitted, request)
        .await
        .is_ok()
}

// Verifies: STF-015.
#[tokio::test]
async fn the_record_of_a_declared_relative_is_closed_from_the_declaration_on() {
    let (world, a, b) = open().await;
    let (maker, checker) = settlers(&world);
    let party = PartyId::new(&*world.clock, &SeededRandom::new(6));
    let about = PrepareChangeRequest {
        r#ref: Code::parse("batch.two").unwrap(),
        to: Some(EntityRef::parse(&party.to_string()).unwrap()),
        amount: Some(kit_money::Money::new(
            kit_money::Currency::parse("USD").unwrap(),
            100,
        )),
        ..prepared(maker.id, b"one", StaffChangeClass::S2)
    };
    prepare(&world, about).await.unwrap();
    let id = newest(&world, "settlement.ApproveBatch");
    sign_at(&world, id, (maker.id, &maker.keys[0], PORTAL))
        .await
        .unwrap();
    assert!(looked_at(&world, checker.id, id).await);
    // Declared while the change is open: nothing of it is shown or signed any more.
    assert_eq!(declare(&world, checker.id, party).await, Ok(false));
    let approved = sign_at(&world, id, (checker.id, &checker.keys[0], CONSOLE)).await;
    assert!(approved.unwrap_err().contains("OWN_RECORD"));
    assert!(why(object(&world, id, checker.id).await).contains("OWN_RECORD"));
    assert!(!looked_at(&world, checker.id, id).await);
    assert_eq!(seen(&world, checker.id).await, 0);
    // Only another access administrator confirms, and nobody takes it back.
    declare(&world, a.id, party).await.unwrap();
    let own = confirm(&world, a.id, (a.id, party)).await;
    assert!(own.unwrap_err().contains("SAME_PERSON"));
    let other = confirm(&world, maker.id, (checker.id, party)).await;
    assert!(other.unwrap_err().contains("STAFF_RIGHT_MISSING"));
    assert_eq!(confirm(&world, a.id, (checker.id, party)).await, Ok(true));
    assert_eq!(confirm(&world, b.id, (checker.id, party)).await, Ok(true));
    let forged = format!(
        "INSERT INTO staff.relative (person_id, party_id, confirmed_by) \
         VALUES ('{}', gen_random_uuid(), '{}')",
        row(maker.id),
        row(a.id)
    );
    refused_with(as_owner(&world, &forged), "WC003", "unconfirmed");
    let undone = format!(
        "UPDATE staff.relative SET party_id = gen_random_uuid() WHERE person_id = '{}'",
        row(checker.id)
    );
    refused_with(as_owner(&world, &undone), "WC003", "confirms, once");
    let party_row = uuid(u128::from_be_bytes(party.to_bytes()));
    assert_eq!(
        world.db.ask(&format!(
            "SELECT count(*) FROM staff.relative WHERE party_id = '{party_row}'"
        )),
        "2"
    );
}

// Verifies: STF-020, STF-031.
#[tokio::test]
async fn a_right_that_ended_after_a_change_was_opened_signs_nothing() {
    let (world, a, _) = open().await;
    let (maker, checker) = settlers(&world);
    let request = prepared(maker.id, b"one", StaffChangeClass::S2);
    prepare(&world, request).await.unwrap();
    let id = newest(&world, "settlement.ApproveBatch");
    sign_at(&world, id, (maker.id, &maker.keys[0], PORTAL))
        .await
        .unwrap();
    let given = world.db.ask(&format!(
        "SELECT id::text FROM staff.assignment WHERE person_id = '{}'",
        row(checker.id)
    ));
    let end = EndAssignmentRequest {
        assignment_id: kit_contract::UuidText::parse(&given).unwrap(),
        reason_code: Code::parse("task_ended").unwrap(),
    };
    let admitted = world.by::<op::EndAssignment>(a.id, None);
    change!(world, end_assignment, admitted, end).unwrap();
    let approved = sign_at(&world, id, (checker.id, &checker.keys[0], CONSOLE)).await;
    assert!(approved.unwrap_err().contains("STAFF_RIGHT_MISSING"));
}

// Verifies: STF-025.
#[tokio::test]
async fn with_old_lists_a_staff_member_only_reads_and_stops() {
    let (world, a, _) = open().await;
    let (maker, checker) = settlers(&world);
    let request = prepared(maker.id, b"one", StaffChangeClass::S2);
    prepare(&world, request).await.unwrap();
    let id = newest(&world, "settlement.ApproveBatch");
    *world.parts.settings.lock().unwrap() = Some(Loaded {
        version: None,
        read_at: world.clock_back(3600),
    });
    let party = PartyId::new(&*world.clock, &SeededRandom::new(7));
    let signed = sign_at(&world, id, (maker.id, &maker.keys[0], PORTAL)).await;
    let declared = declare(&world, checker.id, party).await;
    let confirmed = confirm(&world, a.id, (checker.id, party)).await;
    let opened = prepare(&world, prepared(maker.id, b"two", StaffChangeClass::S1)).await;
    for refused in [signed, opened, declared.map(drop), confirmed.map(drop)] {
        assert!(refused.unwrap_err().contains("LISTS_TOO_OLD"));
    }
    assert_eq!(seen(&world, maker.id).await, 1);
    object(&world, id, maker.id).await.unwrap();
}
