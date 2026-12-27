// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reversals by the institution.

use crate::world::{CELL, World, code, key};
use kit_contract::{Admitted, Call, PersonalText, Principal, Signed};
use kit_ids::{CellId, Instant, MovementId, StaffId};
use movement::{
    Fault, MovementError, MovementProofClass, MovementRelation, ReverseRequest, ReverseResponse, op,
};

async fn reverse(
    world: &World,
    id: MovementId,
    two: bool,
    number: u32,
    units: Option<i64>,
) -> Result<ReverseResponse, String> {
    let first = StaffId::from_bytes(StaffId::new(&*world.clock, &*world.random).to_bytes());
    let first = first.map_err(|_| "staff")?;
    let staff = || StaffId::new(&*world.clock, &*world.random);
    #[expect(
        clippy::disallowed_methods,
        reason = "the test stands for the request layer"
    )]
    let mut signed = Signed::proven(first, [code("wallet.movement.reverse")])
        .with_reason(PersonalText::new("sent to the wrong person".to_owned()));
    if two {
        #[expect(
            clippy::disallowed_methods,
            reason = "the test stands for the request layer"
        )]
        let both = signed.proven_twice(staff()).unwrap();
        signed = both;
    }
    let principal = Principal::staff(CellId::parse(CELL).unwrap(), signed);
    let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
    let call = Call::new(principal, deadline).with_key(key(number));
    let admitted = Admitted::<op::Reverse>::check(&call).map_err(|e| format!("{e:?}"))?;
    let request = ReverseRequest {
        movement_id: id,
        amount: units.map(crate::world::money),
        rest: None,
        reason_code: code("wrong_transfer"),
    };
    let context = &mut world.context();
    let done = world.engine.reverse(context, &admitted, request).await;
    done.map_err(|fault| match fault {
        Fault::Refused(MovementError::NotReversible { .. }) => "not_reversible".to_owned(),
        other => format!("{other:?}"),
    })
}

// Verifies: MOV-042, MOV-044.
#[tokio::test]
async fn two_staff_undo_a_movement_once_and_whole() {
    let world = World::new().await;
    let sender = world.person(100_000).await;
    let currency = crate::world::money(0).currency();
    let extra = wallets::WalletPurpose::Extra;
    let receiver = world.wallet_in(sender.party, extra, currency).await;
    let paid = world.pay(&sender, receiver, 5_000).await;
    assert_eq!(
        paid.total,
        Some(paid.amount),
        "the test needs a free transfer"
    );

    let alone = reverse(&world, paid.movement_id, false, 900, None).await;
    assert!(alone.is_err(), "{alone:?}");
    let part = reverse(&world, paid.movement_id, true, 901, Some(1_000)).await;
    assert_eq!(part.unwrap_err(), "not_reversible");

    let undone = reverse(&world, paid.movement_id, true, 902, None).await;
    let undone = undone.unwrap().movement;
    assert_eq!(undone.parent_id, Some(paid.movement_id));
    assert_eq!(undone.relation, Some(MovementRelation::Reverses));
    assert_eq!(undone.proof_class, MovementProofClass::Staff);
    assert_eq!(world.available(sender.wallet).await, 100_000);
    assert_eq!(world.available(receiver).await, 0);
    let more = reverse(&world, paid.movement_id, true, 903, None).await;
    assert!(more.is_err(), "{more:?}");
    assert_eq!(world.available(sender.wallet).await, 100_000);
}
