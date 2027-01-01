// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Saved billers, favourite numbers and reminders: twice the same, entries of others, the
//! limit, and no reminder twice or for a paid bill.

use kit_contract::{Caller, Wire};
use payments::{
    BillFound, ListSavedBillersRequest, Operator, PaymentApi, PaymentError, RemoveBillerRequest,
    RemoveFavouriteRequest, SaveBillerRequest, SaveBillerResponse, SaveFavouriteRequest, op,
};
use serde_json::json;

use crate::bills::{bill, check, refused, set_bill, world};
use crate::world::World;

pub(crate) async fn save(world: &World, biller: &str, account: &str) -> SaveBillerResponse {
    let mut ctx = world.context();
    let admitted = world.call::<op::SaveBiller>(Caller::Customer);
    let value = json!({"billerId": biller, "values": [{"key": "account", "value": account}],
        "nickname": "Home", "reminders": true});
    let request = SaveBillerRequest::accept(value).unwrap();
    let answer = world.module.save_biller(&mut ctx, &admitted, request).await;
    answer.map_err(|e| format!("{e:?}")).unwrap()
}

async fn favourite(world: &World, number: &str) -> Result<String, String> {
    let mut ctx = world.context();
    let admitted = world.call::<op::SaveFavourite>(Caller::Customer);
    let request = SaveFavouriteRequest::accept(json!({"number": number})).unwrap();
    let answer = world
        .module
        .save_favourite(&mut ctx, &admitted, request)
        .await;
    answer
        .map(|a| a.favourite.favourite_id.as_str().to_owned())
        .map_err(|e| format!("{e:?}"))
}

/// The number of saved billers and of favourites that this person sees.
async fn listed(world: &World, another: bool) -> (usize, usize) {
    let mut ctx = world.context();
    let admitted = if another {
        world.other::<op::ListSavedBillers>()
    } else {
        world.call::<op::ListSavedBillers>(Caller::Customer)
    };
    let request = ListSavedBillersRequest::accept(json!({})).unwrap();
    let answer = world
        .module
        .list_saved_billers(&mut ctx, &admitted, request);
    let answer = answer.await.map_err(|e| format!("{e:?}")).unwrap();
    (answer.billers.len(), answer.favourites.len())
}

pub(crate) async fn remove_saved(world: &World, another: bool, id: &str) -> bool {
    let mut ctx = world.context();
    let admitted = if another {
        world.other::<op::RemoveBiller>()
    } else {
        world.call::<op::RemoveBiller>(Caller::Customer)
    };
    let request = RemoveBillerRequest::accept(json!({"savedId": id})).unwrap();
    let cause = kit_db::Cause::operation("payment.RemoveBiller");
    ctx.transaction_boxed(cause, |tx| {
        let (admitted, request) = (&admitted, request.clone());
        Box::pin(async move {
            let done = world.module.remove_biller(tx, admitted, request).await;
            Ok::<_, kit_db::DbError>(done.is_ok())
        })
    })
    .await
    .unwrap()
}

async fn remove_favourite(world: &World, another: bool, id: &str) -> bool {
    let mut ctx = world.context();
    let admitted = if another {
        world.other::<op::RemoveFavourite>()
    } else {
        world.call::<op::RemoveFavourite>(Caller::Customer)
    };
    let request = RemoveFavouriteRequest::accept(json!({"favouriteId": id})).unwrap();
    let cause = kit_db::Cause::operation("payment.RemoveFavourite");
    ctx.transaction_boxed(cause, |tx| {
        let (admitted, request) = (&admitted, request.clone());
        Box::pin(async move {
            let done = world.module.remove_favourite(tx, admitted, request).await;
            Ok::<_, kit_db::DbError>(done.is_ok())
        })
    })
    .await
    .unwrap()
}

// Verifies: PMT-040 (I).
#[tokio::test]
async fn a_saved_biller_is_kept_once_and_is_only_its_owners() {
    let (world, id) = world().await;
    let first = save(&world, &id, "12345678").await.saved;
    assert_eq!(first.reference_masked.as_str(), "•••• 5678");
    let again = save(&world, &id, "12345678").await.saved;
    assert_eq!(again.saved_id, first.saved_id);
    assert_eq!(listed(&world, false).await, (1, 0));
    assert_eq!(listed(&world, true).await, (0, 0));
    let stored = world
        .db
        .ask("SELECT saved_biller::text FROM payment.saved_biller");
    assert!(!stored.contains("12345678") && !stored.contains("Home"));
    let saved = first.saved_id.to_string();
    assert!(!remove_saved(&world, true, &saved).await, "of another");
    assert!(remove_saved(&world, false, &saved).await);
    assert!(!remove_saved(&world, false, &saved).await);
    assert_eq!(listed(&world, false).await, (0, 0));
}

// Verifies: PMT-054 (I).
#[tokio::test(flavor = "multi_thread")]
async fn favourites_stop_at_the_limit() {
    let (world, _) = world().await;
    world.stub.rules.lock().unwrap().favourites_max = 2;
    let numbers = ["+999911000007", "+999911000008", "+999911000009"];
    for number in numbers {
        let operator = Operator {
            number: number.to_owned(),
            code: "tele".to_owned(),
        };
        world
            .stub
            .set(|s| s.operators.insert(number.to_owned(), operator));
    }
    assert!(favourite(&world, "0911000007").await.is_err());
    let unknown = favourite(&world, "+999900000000").await.unwrap_err();
    assert_eq!(unknown, refused(PaymentError::OperatorNotFound));
    let first = favourite(&world, numbers[0]).await.unwrap();
    let (two, three) = tokio::join!(favourite(&world, numbers[1]), favourite(&world, numbers[2]));
    assert_eq!(two.is_ok(), three.is_err(), "one of two");
    assert_eq!(favourite(&world, numbers[0]).await.unwrap(), first);
    assert_eq!(listed(&world, false).await, (0, 2));
    let all = "SELECT string_agg(favourite::text, '') FROM payment.favourite";
    assert!(!world.db.ask(all).contains("911000007"));
    assert!(!remove_favourite(&world, true, &first).await, "of another");
    assert!(remove_favourite(&world, false, &first).await);
}

pub(crate) async fn remind(world: &World, today: &str) -> String {
    today.clone_into(&mut world.stub.rules.lock().unwrap().today);
    let mut ctx = world.context();
    world.module.remind(&mut ctx, 10).await.unwrap();
    world.db.ask(
        "SELECT count(*) FROM payment.kit_outbox AS o JOIN payment.saved_biller AS s \
         ON s.id = o.subject AND s.party_id = o.data::jsonb->>'partyId' \
         WHERE o.kind = 'payment.billDue.v1'",
    )
}

// Verifies: PMT-041 (F).
#[tokio::test]
async fn a_bill_is_reminded_of_twice_and_not_when_it_is_paid() {
    let (world, id) = world().await;
    save(&world, &id, "12345678").await;
    // The bill is due on 2026-12-04.
    let first = bill("12345678", Some("a"), 500);
    set_bill(&world, "12345678", BillFound::Due(first));
    assert_eq!(remind(&world, "2026-11-30").await, "0");
    assert_eq!(remind(&world, "2026-12-01").await, "1");
    assert_eq!(remind(&world, "2026-12-02").await, "1");
    assert_eq!(remind(&world, "2026-12-04").await, "2");
    assert_eq!(remind(&world, "2026-12-04").await, "2");
    // The next bill is paid before its day: nothing more.
    let next = bill("12345678", Some("b"), 500);
    set_bill(&world, "12345678", BillFound::Due(next));
    let lookup = check(&world, &id, "12345678").await.unwrap().bill.lookup_id;
    crate::paying::complete(&world, lookup.as_str(), 500).await;
    world.age(
        "payment.saved_biller",
        "UPDATE payment.saved_biller SET looked_on = NULL",
    );
    assert_eq!(remind(&world, "2026-12-04").await, "2");
}

// Verifies: PMT-048 (I).
#[tokio::test]
async fn an_inactive_party_gets_no_reminder_and_lists_are_bounded() {
    let (world, id) = world().await;
    save(&world, &id, "12345678").await;
    save(&world, &id, "87654321").await;
    for account in ["12345678", "87654321"] {
        set_bill(
            &world,
            account,
            BillFound::Due(bill(account, Some(account), 500)),
        );
    }
    let party = world
        .db
        .ask("SELECT min(party_id) FROM payment.saved_biller");
    // The answer of `parties` alone stops it, and so does the event alone.
    world.stub.set(|s| s.inactive = vec![party.clone()]);
    assert_eq!(remind(&world, "2026-12-04").await, "0");
    world.stub.set(|s| s.inactive.clear());
    let party = kit_ids::PartyId::parse(&party).unwrap();
    let mut ctx = world.context();
    let stopped = world.module.party_status_changed(&mut ctx, party, false);
    stopped.await.unwrap();
    assert_eq!(remind(&world, "2026-12-04").await, "0");
    let back = world.module.party_status_changed(&mut ctx, party, true);
    back.await.unwrap();
    assert_eq!(remind(&world, "2026-12-04").await, "2");
    world.stub.rules.lock().unwrap().saved_list_max = 1;
    assert_eq!(listed(&world, false).await.0, 1);
}
