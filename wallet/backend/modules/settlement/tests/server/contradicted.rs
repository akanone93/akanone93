// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the engine of movements says about a result against a final state.

use kit_ids::{BusinessDate, MovementId};
use kit_money::{Currency, Money};
use settlement::*;

use crate::far::{BANK, DAY};
use crate::world::World;

fn said(last: u8, carried_out: bool) -> Contradicted {
    let mut id = [0; 16];
    (id[6], id[8], id[15]) = (0x70, 0x80, last);
    Contradicted {
        movement: MovementId::from_bytes(id).unwrap(),
        source: BANK.to_owned(),
        business_date: BusinessDate::parse(DAY).unwrap(),
        amount: Money::new(Currency::parse("ETB").unwrap(), 250_000),
        carried_out,
    }
}

// Verifies: STL-064, STL-080, STL-082 (I, F).
#[tokio::test(flavor = "multi_thread")]
async fn a_contradiction_opens_one_exception_and_alerts_staff_once() {
    let world = World::new().await;
    let (paid, unpaid) = (said(1, true), said(2, false));
    // Said twice at once, and again.
    let (mut one, mut two) = (world.context(), world.context());
    let (first, second) = tokio::join!(
        world.module.contradicted(&mut one, &paid),
        world.module.contradicted(&mut two, &paid),
    );
    assert_eq!((first, second), (Ok(()), Ok(())));
    let mut context = world.context();
    for said in [&paid, &unpaid, &unpaid] {
        let again = world.module.contradicted(&mut context, said).await;
        assert_eq!(again, Ok(()));
    }
    let shown = "SELECT string_agg(concat_ws(' ', kind, source, amount, customer_charged, state), \
                 ', ' ORDER BY movement_id) FROM settlement.exception";
    let wanted =
        format!("contradicts_final {BANK} 250000 f open, contradicts_final {BANK} 250000 t open");
    assert_eq!(world.ask(shown), wanted);
    let events = "SELECT count(*) FROM settlement.kit_outbox \
                  WHERE kind = 'settlement.exceptionOpened.v1'";
    assert_eq!(world.ask(events), "2");
    world.module.tend(&mut context).await.unwrap();
    world.module.tend(&mut context).await.unwrap();
    let told = world.parts.state().far.errands.clone();
    let alerts = |e: &&(String, Errand)| matches!(&e.1, Errand::Alert { reason, .. } if reason == "contradicts_final");
    assert_eq!(told.iter().filter(alerts).count(), 2);
    let queued = |e: &&(String, Errand)| matches!(&e.1, Errand::QueuePut { .. });
    assert_eq!(told.iter().filter(queued).count(), 2);
}
