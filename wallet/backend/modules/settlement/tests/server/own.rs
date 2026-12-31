// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Whose batches a pass opens, also where `merchants` or `agents` hands it on.
#![allow(
    clippy::disallowed_methods,
    reason = "the test stands in for the request layer that has checked the pass"
)]

use kit_contract::testing::{COMPANY, PERSON};
use kit_contract::{
    ActingFor, Admitted, Call, Caller, Code, Declared, EntityRef, Hash, Module, Principal, Session,
};
use kit_ids::{CellId, PartyId, SessionId};
use settlement::*;

use crate::world::{MERCHANT, World, days_ago};

/// A call of a module; with a person, below the pass of that person.
fn call<O: Declared>(module: Module, person: Option<(Caller, Option<ActingFor>)>) -> Admitted<O> {
    let cell = CellId::parse(CELL).unwrap();
    let purpose = module.purposes().first().unwrap();
    let mut principal = Principal::module(cell, module, purpose).unwrap();
    if let Some((role, whom)) = person {
        let id = SessionId::parse("ses_01jv000000e00800000000000a").unwrap();
        let key = Hash::parse(&"ab".repeat(32)).unwrap();
        let session = Session::proven(id, PartyId::parse(PERSON).unwrap(), key);
        principal = principal.for_person(session, role, whom).unwrap();
    }
    Admitted::check(&Call::new(principal, days_ago(-1))).unwrap()
}

const CELL: &str = "cel_01jv000000e00800000000000c";

fn acting(whom: &str, rights: &[&str]) -> ActingFor {
    let rights = rights.iter().map(|right| Code::parse(right).unwrap());
    ActingFor::proven(EntityRef::parse(whom).unwrap(), rights)
}

async fn batches(
    world: &World,
    module: Module,
    person: Option<(Caller, Option<ActingFor>)>,
) -> Option<usize> {
    let request = ListBatchesRequest {
        counterparty: Some(Code::parse(MERCHANT).unwrap()),
        party_id: None,
        state: None,
        kind: None,
        from_date: None,
        to_date: None,
        page_size: None,
        page_token: None,
    };
    let admitted = call(module, person);
    let mut context = world.context();
    let found = world.module.list_batches(&mut context, &admitted, request);
    found.await.ok().map(|found| found.batches.len())
}

// Verifies: ARC-087, MER-071, STL-035.
#[tokio::test(flavor = "multi_thread")]
async fn a_pass_opens_the_batches_of_its_own_party_only() {
    // The merchant belongs to `COMPANY`.
    let world = World::agreed(100, 0).await;
    let merchants = |whom| batches(&world, Module::Merchants, Some((Caller::Merchant, whom)));
    let seen = merchants(Some(acting(COMPANY, &["shop.report"]))).await;
    assert!(seen.is_some());
    assert_eq!(
        merchants(Some(acting(COMPANY, &["shop.owner"]))).await,
        seen
    );
    // Without the right, for another company, for a shop that nobody can place, and for oneself.
    assert_eq!(merchants(Some(acting(COMPANY, &["shop.sell"]))).await, None);
    assert_eq!(
        merchants(Some(acting(PERSON, &["shop.report"]))).await,
        None
    );
    let shop = "sto_01jv000000e00800000000000a";
    assert_eq!(merchants(Some(acting(shop, &["shop.report"]))).await, None);
    assert_eq!(merchants(None).await, None);
    let agent = batches(&world, Module::Agents, Some((Caller::Agent, None)));
    assert_eq!(agent.await, None);
    // A job has no person; the register of calls names who may ask then.
    assert_eq!(batches(&world, Module::Reporting, None).await, seen);
}

// Verifies: ARC-087, STL-027.
#[tokio::test(flavor = "multi_thread")]
async fn a_report_right_shows_and_never_prepares_a_payout() {
    let world = World::agreed(100, 0).await;
    let ask = async |rights: &[&str]| {
        let request = PreparePayOutNowRequest {
            counterparty: Code::parse(MERCHANT).unwrap(),
            currency: kit_money::Currency::parse("ETB").unwrap(),
            pay_to: SettlementPayTo::Wallet,
        };
        let person = Some((Caller::Merchant, Some(acting(COMPANY, rights))));
        let admitted = call(Module::Merchants, person);
        let (module, mut context) = (&world.module, world.context());
        let plan = module.prepare_pay_out_now(&mut context, &admitted, request);
        format!("{:?}", plan.await)
    };
    assert!(ask(&["shop.report"]).await.contains("WLT-0004"));
    // The owner comes past this check: what stops the payout here is another reason.
    assert!(!ask(&["shop.owner"]).await.contains("WLT-0004"));
}
