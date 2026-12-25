// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The closure interface passes its checks on a real database.

use core::future::Future;

use kit_contract::shared::closure::{self, ClosureParticipant};
use kit_contract::suite::Bench;
use kit_contract::testing::PERSON;
use kit_contract::{Body, Call, Door, Halted, Operation, enter, leave};
use trust::CLOSURE_CASES;

use crate::interface::Stage;
use crate::rows::{LEAVER, counted, of_party, put, relation, report};
use crate::world::{OTHER, World};

struct Closing {
    world: World,
    before: usize,
}

impl Door for Closing {
    fn operations(&self) -> &'static [Operation] {
        closure::OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        let world = &self.world;
        let mut context = world.context();
        if operation == "ListObligations" {
            let (admitted, request) = enter::<closure::op::ListObligations>(call, request)?;
            let done = world
                .module
                .list_obligations(&mut context, &admitted, request)
                .await;
            Ok(leave(&done.map_err(kit_contract::Refusal::pass)?))
        } else {
            let (admitted, request) = enter::<closure::op::Close>(call, request)?;
            let done = world.module.close(&mut context, &admitted, request).await;
            Ok(leave(&done.map_err(kit_contract::Halt::pass)?))
        }
    }
}

struct ClosingStage(Stage);

impl Bench for ClosingStage {
    type Door = Closing;

    async fn stage(&self, _: &str) -> Closing {
        let world = self.0.world().await;
        let rows = report(1, PERSON) + &relation(1, LEAVER, OTHER, "active");
        let code = format!(
            "INSERT INTO trust.stop_code (party_id, code_mac, cause_id)
             VALUES ('{}', sha256('code'), gen_random_uuid());",
            of_party(LEAVER)
        );
        put(&world, &(rows + &code));
        let before = counted(&world);
        Closing { world, before }
    }

    fn effects(&self, door: &Closing) -> impl Future<Output = usize> + Send {
        core::future::ready(counted(&door.world).saturating_sub(door.before))
    }
}

// Verifies: TRS-085, ARC-070.
#[tokio::test(flavor = "multi_thread")]
async fn the_closure_passes_its_suite() {
    let stage = ClosingStage(Stage::new());
    let found = Box::pin(closure::suite(&stage, CLOSURE_CASES)).await;
    assert_eq!(found, Vec::<String>::new());
}
