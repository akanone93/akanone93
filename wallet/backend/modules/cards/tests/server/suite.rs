// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module by its operations, and the suite of its interface on the real database.

use core::future::ready;

use cards::{CASES, CardApi, CardError, OPERATIONS, op};
use kit_contract::suite::{Bench, run};
use kit_contract::{Body, Call, Door, Halted, Operation, enter, leave, unknown_operation};
use kit_db::Cause;
use serde_json::Value;

use crate::world::{OTHER, World, card};

/// The operations of later steps.
const LATER: [&str; 5] = [
    "RaiseDispute",
    "AddDisputeEvidence",
    "WithdrawDispute",
    "PrepareTopUp",
    "HandleDisputeChange",
];

macro_rules! doors {
    ($world:ident, $call:ident, $name:ident, $request:ident;
     $(acts $a:ident $am:ident)*; $(reads $r:ident $rm:ident)*; $(writes $w:ident $wm:ident)*) => {
        match $name {
            $(stringify!($a) => {
                let (admitted, request) = enter::<op::$a>($call, $request)?;
                let answer = $world.module.$am(&mut $world.context(), &admitted, request).await?;
                Ok(leave(&answer))
            })*
            $(stringify!($r) => {
                let (admitted, request) = enter::<op::$r>($call, $request)?;
                let answer = $world.module.$rm(&mut $world.context(), &admitted, request).await?;
                Ok(leave(&answer))
            })*
            $(stringify!($w) => {
                let (admitted, request) = enter::<op::$w>($call, $request)?;
                let module = $world.module.clone();
                let mut context = $world.context();
                let done: Result<_, Done> = context
                    .transaction_boxed(Cause::operation("card.Test"), |tx| {
                        let (module, admitted) = (module.clone(), &admitted);
                        let request = request.clone();
                        Box::pin(async move {
                            module.$wm(tx, admitted, request).await.map_err(|e| Done(e.into()))
                        })
                    })
                    .await;
                Ok(leave(&done.map_err(|e| e.0)?))
            })*
            _ => Err(unknown_operation()),
        }
    };
}

/// One call of one operation by its name, as the request layer would give it.
pub(crate) async fn dispatch(
    world: &World,
    call: &Call,
    name: &str,
    request: Body,
) -> Result<Body, Halted> {
    doors!(world, call, name, request;
        acts Request request acts Activate activate acts Freeze freeze acts Unfreeze unfreeze
        acts Replace replace acts Cancel cancel acts SetControls set_controls
        acts SetLimits set_limits acts Block block acts Unblock unblock
        acts HandleAuthorisation handle_authorisation acts HandleReversal handle_reversal
        acts StartWalletProvisioning start_wallet_provisioning acts RemoveToken remove_token
        acts AnswerOnlineApproval answer_online_approval acts RaiseDispute raise_dispute
        acts AddDisputeEvidence add_dispute_evidence acts WithdrawDispute withdraw_dispute
        acts PrepareTopUp prepare_top_up acts HandleClearing handle_clearing
        acts HandleOnlineApprovalRequest handle_online_approval_request
        acts HandleTokenChange handle_token_change
        acts HandleDisputeChange handle_dispute_change;
        reads List list reads Get get reads StartPinChange start_pin_change
        reads StartDetailsView start_details_view reads ListTokens list_tokens
        reads ListAuthorisations list_authorisations reads ListRecurring list_recurring;
        writes ReleaseActivation release_activation writes BlockMerchant block_merchant
        writes HandleStateChange handle_state_change)
}

/// A refusal inside a transaction.
struct Done(Halted);

impl From<kit_db::DbError> for Done {
    fn from(_: kit_db::DbError) -> Self {
        Self(unknown_operation())
    }
}

/// The module in a situation, with what was stored when it was made.
pub(crate) struct Real(pub(crate) World, usize);

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, name: &str, request: Body) -> Result<Body, Halted> {
        Box::pin(dispatch(&self.0, call, name, request)).await
    }
}

struct Stage;

impl Bench for Stage {
    type Door = Real;

    async fn stage(&self, given: &str) -> Real {
        let world = World::seeded().await;
        let one = card(1);
        match given {
            // The seeded person has seven cards already.
            "" => world.outside.get().max_cards = Some(20),
            "the person has all cards" => world.outside.get().max_cards = Some(1),
            "the processor is down" => world.outside.get().down = true,
            "the session has ended" => world.outside.get().session_ended = true,
            "a switch-on is waiting" => world.by_the_owner(&format!(
                "UPDATE cards.control SET settings = jsonb_set(settings::jsonb, '{{unlocks}}', \
                 '[[\"gambling\", 4000000000000]]')::text WHERE card_id = '{one}';"
            )),
            "the caller is a child" => world.by_the_owner(&format!(
                "UPDATE cards.card SET controller = '{OTHER}' WHERE id = '{one}';"
            )),
            "a day limit is set" => world.by_the_owner(&format!(
                "UPDATE cards.control SET limit_day = 5000 WHERE card_id = '{one}';"
            )),
            "the approval has expired" => {
                world.after(core::time::Duration::from_secs(3_600));
            }
            other => panic!("no situation {other}"),
        }
        let before = stored(&world);
        Real(world, before)
    }

    fn effects(&self, door: &Real) -> impl Future<Output = usize> + Send {
        ready(stored(&door.0).saturating_sub(door.1))
    }
}

fn stored(world: &World) -> usize {
    let question = "SELECT (SELECT coalesce(sum(version), 0) FROM cards.card) \
                    + (SELECT coalesce(sum(version), 0) FROM cards.control) \
                    + (SELECT count(*) FROM cards.authorisation) \
                    + (SELECT count(*) FROM cards.reversal) \
                    + (SELECT count(*) FROM cards.clearing) \
                    + (SELECT count(*) FROM cards.online_approval) \
                    + (SELECT count(*) FROM cards.token) \
                    + (SELECT count(*) FROM cards.online_approval WHERE state <> 'waiting') \
                    + (SELECT count(*) FROM cards.token WHERE state = 'removed') \
                    + (SELECT coalesce(sum(position), 0) FROM cards.token)";
    let provisioned = world.outside.get().provisioned.len();
    world.db.ask(question).parse::<usize>().unwrap() + provisioned
}

// Verifies: CRD-028.
// Verifies: CRD-024.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_suite_for_what_is_built() {
    let built = |name: &str| !LATER.contains(&name);
    let table: Vec<Operation> = OPERATIONS
        .iter()
        .filter(|o| built(o.name))
        .copied()
        .collect();
    let all: Value = serde_json::from_str(CASES).unwrap();
    let cases: Vec<&Value> = all
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| built(c["operation"].as_str().unwrap()) && c["given"] != "a debt is open")
        .collect();
    let later: Vec<_> = <CardError as kit_contract::ContractError>::codes()
        .iter()
        .filter(|code| {
            [1913, 1914, 1915, 1917, 1918, 1919]
                .iter()
                .any(|n| code.to_string() == format!("WLT-{n}"))
        })
        .copied()
        .collect();
    let cases = serde_json::to_string(&cases).unwrap();
    let found = Box::pin(run::<_, CardError>(&Stage, table.leak(), &cases, &later)).await;
    assert!(found.is_empty(), "{}", found.join("\n"));
}
