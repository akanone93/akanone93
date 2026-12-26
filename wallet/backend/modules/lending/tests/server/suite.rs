// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module by its operations, and the suite of its interface on the real database.

use core::future::{Future, ready};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use kit_contract::suite::Bench;
use kit_contract::{Body, Call, Door, Halted, Operation, enter, leave, unknown_operation};
use kit_db::Cause;
use lending::{LendingApi, OPERATIONS, op};

use crate::world::World;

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
                    .transaction_boxed(Cause::operation("lending.Test"), |tx| {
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
        acts StartApplication start_application acts SaveStep save_step
        acts SubmitApplication submit_application acts WithdrawApplication withdraw_application
        acts AcceptOffer accept_offer acts AnswerGuarantee answer_guarantee
        acts GetGuarantee get_guarantee
        acts SetAutoRepayment set_auto_repayment acts CancelLoan cancel_loan
        acts AcceptHardshipOption accept_hardship_option acts DecideApplication decide_application
        acts DecideHardship decide_hardship acts WriteOff write_off
        acts ConfirmFraud confirm_fraud acts ReleaseAllowance release_allowance
        acts RunDayEnd run_day_end;
        reads ListProducts list_products reads CheckEligibility check_eligibility
        reads CheckCover check_cover reads GetApplication get_application
        reads ListApplications list_applications reads ListLoans list_loans reads GetLoan get_loan
        reads PrepareRepayment prepare_repayment reads GetAllowance get_allowance;
        writes OpenOffer open_offer writes RequestReview request_review
        writes InviteGuarantor invite_guarantor writes RequestHardship request_hardship
        writes DisputeRecord dispute_record writes StopPenalty stop_penalty
        writes RecordContact record_contact writes DecideDispute decide_dispute)
}

/// A refusal inside a transaction.
struct Done(Halted);

impl From<kit_db::DbError> for Done {
    fn from(_: kit_db::DbError) -> Self {
        Self(unknown_operation())
    }
}

/// The module in a situation, with what was stored when it was made.
pub(crate) struct Real(Arc<World>, usize);

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, name: &str, request: Body) -> Result<Body, Halted> {
        Box::pin(dispatch(&self.0, call, name, request)).await
    }
}

/// A database is made anew only for a situation of which the last one was changed: most calls
/// of the suite are refused or only read, and leave it as it was.
#[derive(Default)]
struct Stage(Mutex<BTreeMap<String, Staged>>);

type Staged = (Arc<World>, String);

impl Bench for Stage {
    type Door = Real;

    async fn stage(&self, given: &str) -> Real {
        let kept = self.0.lock().unwrap().get(given).cloned();
        let world = match kept {
            Some((world, picture)) if world.picture() == picture => world,
            _ => Arc::new(World::staged(given).await),
        };
        let entry = (Arc::clone(&world), world.picture());
        self.0.lock().unwrap().insert(given.to_owned(), entry);
        let before = world.stored();
        Real(world, before)
    }

    fn effects(&self, door: &Real) -> impl Future<Output = usize> + Send {
        ready(door.0.stored().saturating_sub(door.1))
    }
}

// Verifies: LND-001.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_suite_where_it_is_built() {
    let found = lending::suite::run(&Stage::default()).await;
    let faults = found;
    assert!(faults.is_empty(), "{faults:#?}");
}
