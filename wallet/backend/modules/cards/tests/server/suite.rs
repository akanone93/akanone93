// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module by its operations, and the suite of its interface on the real database.

use core::future::ready;

use cards::ports::CashHold;
use cards::{CASES, CardApi, CardError, OPERATIONS, op};
use kit_contract::suite::{Bench, run};
use kit_contract::testing::Ask;
use kit_contract::{
    Body, Call, Caller, Door, Halted, Module, Operation, enter, leave, unknown_operation,
};
use kit_db::Cause;
use serde_json::Value;

use crate::world::{OTHER, Who, World, card};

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
        acts PrepareTopUp prepare_top_up acts PrepareCash prepare_cash
        acts ShowCashCode show_cash_code acts HandleClearing handle_clearing
        acts HandleOnlineApprovalRequest handle_online_approval_request
        acts HandleTokenChange handle_token_change
        acts HandleDisputeChange handle_dispute_change;
        reads List list reads Get get reads GetMasked get_masked
        reads StartPinChange start_pin_change
        reads StartDetailsView start_details_view reads ListTokens list_tokens
        reads ListAuthorisations list_authorisations reads ListRecurring list_recurring
        reads ListCashOrders list_cash_orders reads ListForeignPayments list_foreign_payments;
        writes ReleaseActivation release_activation writes BlockMerchant block_merchant
        writes HandleStateChange handle_state_change writes CancelCash cancel_cash
        writes HandleCashRequest handle_cash_request writes HandleCashReport handle_cash_report)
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

/// A filed dispute with this number, on this card, of the movement with these last digits.
fn dispute(n: u32, of: u32, movement: &str) -> String {
    format!(
        "INSERT INTO cards.dispute VALUES ('01920000-0000-7000-8000-00000000000{n}', '{}', \
         'sample', 'mov_01m8qedc00e008000000000{movement}', 100, 'XAF', 'other', '[]', '[]', NULL, \
         'raised', 0, 1, NULL, NULL, false, false, 'none', NULL, 'none', 'none', \
         gen_random_uuid());
         UPDATE cards.dispute SET state = 'with_processor', dispute_ref = 'dsp-{n}' \
         WHERE id = '01920000-0000-7000-8000-00000000000{n}';",
        card(of)
    )
}

/// Orders of cash: 1 and 2 confirmed, 3 of somebody else, 4 with a code, 5 asked for by a
/// machine, 6 not confirmed. The rule that a person has one order rests here.
fn cash_orders(world: &World) {
    let mut rows = vec!["DROP INDEX cards.cash_open;".to_owned()];
    for (n, state) in [
        (1, "quoted"),
        (2, "quoted"),
        (3, "quoted"),
        (4, "ready"),
        (5, "asked"),
        (6, "quoted"),
    ] {
        let id = format!("01920000-0000-7000-8000-00000000c00{n}");
        let quote = format!("qte_01m8qedc00e0080000000001{n:02}");
        let movement = format!("mov_01m8qedc00e0080000000001{n:02}");
        let coded = if state == "quoted" {
            "NULL, NULL, NULL".to_owned()
        } else {
            let mark = crate::world::code_mark(&id, "123456");
            format!("'{movement}', '90000000{n}', '{mark}'")
        };
        let person = if n == 3 { OTHER } else { crate::world::PERSON };
        let (now, began) = (crate::world::NOW, crate::world::BEGAN);
        let asked = if state == "asked" {
            now.to_string()
        } else {
            "NULL".to_owned()
        };
        rows.push(format!(
            "INSERT INTO cards.cash_order VALUES ('{id}', '{person}', '{}', 'XAF', 1000, 1010, \
             '{quote}', {coded}, {}, {began}, {asked}, '{state}', NULL, 'open', {}, \
             gen_random_uuid());",
            crate::world::WALLET,
            now + 3_600_000,
            now + 3_600_000,
        ));
        let hold = if n == 6 {
            CashHold::Waiting
        } else {
            CashHold::Held(movement)
        };
        world.outside.get().cash_holds.insert(quote, hold);
    }
    rows.push(format!(
        "INSERT INTO cards.cash_question VALUES ('sample', 'cash-0', repeat('0', 64), \
         '01920000-0000-7000-8000-00000000c005', {}, gen_random_uuid());",
        crate::world::NOW
    ));
    world.by_the_owner(&rows.join("\n"));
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
            "the window has passed" => {
                world.after(core::time::Duration::from_hours(24 * 121));
            }
            "a dispute is open" => world.by_the_owner(&dispute(4, 8, "009")),
            "the outside card is refused" => world.outside.get().no_topup = true,
            "a debt is open" => world.by_the_owner(&format!(
                "INSERT INTO cards.debt VALUES (gen_random_uuid(), '{one}', \
                 '{}', NULL, 'seed', 'w', 'XAF', 5, 5, 'open', 1, gen_random_uuid());",
                crate::world::PERSON
            )),
            "cash is switched off" => world.outside.get().no_cash = true,
            "orders of cash are open" => cash_orders(&world),
            other => panic!("no situation {other}"),
        }
        // A completed payment to dispute, on a card of the person.
        world.by_the_owner(&format!(
            "INSERT INTO cards.authorisation VALUES ('01920000-0000-7000-8000-0000000000bb', '{}', \
             'sample', 'paid', sha256('y'), 'chip', 'grocery', 'XA', 100, 'XAF', 100, 'XAF', 0, \
             'cleared', NULL, 'mov_01m8qedc00e008000000000009', false, '2026-10-01', '2026-10', \
             0, {}, false, false, gen_random_uuid());",
            card(8),
            crate::world::BEGAN
        ));
        for n in [1, 2, 3] {
            // The third is of somebody else.
            let of = if n == 3 { 2 } else { 1 };
            world.by_the_owner(&dispute(n, of, &format!("00{}", n + 1)));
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
                    + (SELECT coalesce(sum(position), 0) FROM cards.token) \
                    + (SELECT count(*) + coalesce(sum(jsonb_array_length(evidence)), 0) \
                       + coalesce(sum(position), 0) FROM cards.dispute) \
                    + (SELECT count(*) FILTER (WHERE state = 'withdrawn') FROM cards.dispute) \
                    + (SELECT count(*) FROM cards.topup) \
                    + (SELECT count(*) + count(number) + count(asked_ms) \
                       + count(*) FILTER (WHERE money <> 'open') FROM cards.cash_order) \
                    + (SELECT count(*) FROM cards.cash_question)";
    let provisioned = world.outside.get().provisioned.len();
    world.db.ask(question).parse::<usize>().unwrap() + provisioned
}

// Verifies: CRD-028.
// Verifies: CRD-024.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_suite_for_what_is_built() {
    let all: Value = serde_json::from_str(CASES).unwrap();
    let cases: Vec<&Value> = all.as_array().unwrap().iter().collect();
    let cases = serde_json::to_string(&cases).unwrap();
    let found = Box::pin(run::<_, CardError>(&Stage, OPERATIONS, &cases, &[])).await;
    assert!(found.is_empty(), "{}", found.join("\n"));
}

// Verifies: ARC-004, ARC-071.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_for_a_message_is_two_fields_and_only_the_messages_module_asks() {
    let world = World::seeded().await;
    let request = || serde_json::json!({ "cardId": card(1) });
    let answer = world.by(Who::Messages, "GetMasked", request()).await;
    let answer = answer.unwrap();
    let fields: Vec<&str> = answer
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(fields, ["kind", "lastFour"]);
    let unknown = serde_json::json!({ "cardId": card(0) });
    let unknown = world.by(Who::Messages, "GetMasked", unknown).await;
    assert_eq!(unknown.unwrap_err(), "WLT-0004");
    let found = OPERATIONS.iter().find(|o| o.name == "GetMasked").unwrap();
    for module in Module::ALL.iter().filter(|m| **m != Module::Messages) {
        let ask = Ask::new(found, Caller::System)
            .unwrap()
            .from_module(*module);
        let Some(call) = ask.call() else { continue };
        let done = Box::pin(dispatch(&world, &call, "GetMasked", Body::new(request()))).await;
        let refused =
            matches!(done, Err(Halted::Refused(r)) if r.failure.code().to_string() == "WLT-0005");
        assert!(refused, "{}", module.name());
    }
}

impl kit_contract::suite::Stops for Stage {
    fn stop_at(&self, door: &Real, nth: u32) {
        door.0.stop.arm(nth);
    }

    async fn restart(&self, door: &Real) {
        door.0
            .by_the_owner("UPDATE cards.request SET taken_ms = 0;");
    }
}

// Verifies: VER-051, VER-053 (F).
#[tokio::test(flavor = "multi_thread")]
async fn every_change_survives_a_stop_at_each_of_its_boundaries() {
    let bench = &Stage;
    let run = kit_contract::suite::stops(bench, OPERATIONS, cards::CASES);
    let mut stopped = Box::pin(run).await;
    // A yes that was not written before the stop is never given: the repeat is refused and the
    // money goes back (CRD-042). An attempt counts before the processor is asked, also one that
    // was stopped (CRD-021).
    let meant = [
        "approved: after a stop at boundary 2, the answer differs from the sample at approvedAmount",
        "activated: after a stop at boundary 2, 3 effects instead of 2",
    ];
    let kept = stopped.findings.len();
    stopped
        .findings
        .retain(|finding| !meant.contains(&finding.as_str()));
    assert_eq!(kept, stopped.findings.len() + meant.len());
    assert_eq!(stopped.findings, Vec::<String>::new());
    assert!(stopped.stops > 0);
}
