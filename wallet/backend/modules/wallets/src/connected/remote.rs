// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations of `WalletProvider` in connected mode (wallets.md §4.1). A change goes
//! to the provider under its recorded step first, then answer, mirror journal and `commit_with`
//! become final together, once for each key. The hold of a movement has the ID of the movement.

use core::time::Duration;

use kit_contract::{Admitted, CommitWith, DbStore, Declared, Halt, Refused, Wire};
use kit_db::{Cause, Context, IdempotencyKey, Intention, Tx, Work};
use kit_errors::{Failure, GeneralError, ToRead, UnknownCode, Unresolved};
use kit_ids::{HoldId, MovementId, PartyId, WalletId};
use kit_money::{Currency, Money};
use ledger::LedgerPostingLine;

use super::steps::{Outcome, Step};
use super::transfer::{row, run_row};
use super::{RemoteChange, RemoteLine};
use crate::money::Use;
use crate::native::once::{Stored, WalletModule, passed, prepared, stop};
use crate::provider::{PlaceHoldRequest, PlaceHoldResponse, ProviderHoldFor, confirmed, op};
use crate::queries::{HoldAsk, HoldRead, LastBalance, RemoteWallet, StoredAnswers};
use crate::{Fault, ModalProvider, WalletError};

pub(crate) type Halted = Halt<WalletError>;

pub(crate) fn halt(fault: Fault) -> Halted {
    match stop(fault) {
        crate::native::once::Stop::Refused(refused) => Halt::Passed(*refused),
        crate::native::once::Stop::Database(error) => Halt::Passed(Refused::from(passed(error))),
        crate::native::once::Stop::First(_) => general(GeneralError::NotAllowed),
    }
}

pub(crate) fn general(error: GeneralError) -> Halted {
    Halt::Passed(Refused::from(error))
}

pub(crate) fn unknown(movement: MovementId) -> Halted {
    Halt::Unknown(Unresolved::new(
        UnknownCode::DEADLINE_EXCEEDED,
        ToRead::from(movement),
    ))
}

pub(crate) fn down() -> GeneralError {
    GeneralError::DependencyUnavailable {
        after: Duration::from_secs(5),
    }
}

/// A change that the mode does not offer is rejected, never left out silently.
pub(crate) const ABSENT: GeneralError = GeneralError::FeatureDisabled;

/// What one posting does at the provider and in the own ledger.
#[derive(Clone)]
pub(super) struct Sides {
    pub(super) bank: Vec<RemoteLine>,
    pub(super) own: Vec<LedgerPostingLine>,
    /// The wallet that pays and the wallet that gets, at most one each.
    pub(super) pays: Option<(WalletId, String, Money)>,
    pub(super) gets: Option<(WalletId, String, Money)>,
}

/// A call that has passed the provider and only waits for its answer to become final.
pub(super) struct Own {
    pub(super) context: Context,
    pub(super) key: IdempotencyKey,
    pub(super) intent: ledger::Intent,
    pub(super) stored: bool,
}

impl ModalProvider {
    pub(super) async fn own<O: Declared, C: Wire>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        request: &C,
    ) -> Result<Own, Halted> {
        let (mut context, key, intent) = prepared(&self.database, ctx, admitted, request).await?;
        let (row, module) = (key.row(), intent.module.as_str().to_owned());
        let stored = self
            .connected
            .commit(&mut context, "stored", move |tx| {
                let module = module.clone();
                Box::pin(async move {
                    let found = tx.all::<StoredAnswers>((row, &module)).await?;
                    Ok(!found.is_empty())
                })
            })
            .await
            .map_err(halt)?;
        Ok(Own {
            context,
            key,
            intent,
            stored,
        })
    }

    /// The answer, what follows from it and `commit_with`, once for the key.
    pub(super) async fn finish<A, W, F>(
        &self,
        mut own: Own,
        cause: &'static str,
        with: &W,
        build: F,
    ) -> Result<A, Halted>
    where
        A: Wire + Send + Sync,
        W: CommitWith<DbStore, A>,
        F: for<'t, 'e> Fn(&'t mut Tx<'e>) -> Work<'t, A, Fault> + Send + Sync,
    {
        self.connected
            .boundaries
            .step_boundary(kit_flow::Boundary::new(
                super::steps::FLOW,
                "answer",
                kit_flow::Moment::BeforeChange,
            ));
        let intention = Intention::new(WalletModule, own.key).kept_for_ever();
        let build = &build;
        let done = own
            .context
            .once_boxed(intention, Cause::operation(cause), |tx| {
                Box::pin(async move {
                    let answer = build(tx).await.map_err(stop)?;
                    let taken = with.commit(tx, &answer).await;
                    taken.map_err(|failure| {
                        crate::native::once::Stop::Refused(Box::new(failure.into()))
                    })?;
                    Ok::<_, crate::native::once::Stop>(Stored(answer))
                })
            });
        match done.await {
            Ok(once) => Ok(once.answer().0),
            Err(crate::native::once::Stop::Refused(refused)) => Err(Halt::Passed(*refused)),
            Err(crate::native::once::Stop::Database(error)) => {
                Err(Halt::Passed(passed(error).into()))
            }
            Err(crate::native::once::Stop::First(_)) => Err(Halt::Passed(
                Failure::internal(Fault::Damaged("refusal")).into(),
            )),
        }
    }

    /// The reference of a wallet and its present state, which must be there to decide.
    pub(super) async fn present(
        &self,
        ctx: &mut Context,
        wallet: WalletId,
    ) -> Result<(String, Money), Halted> {
        let reference = self
            .connected
            .commit(ctx, "reference", move |tx| {
                Box::pin(async move {
                    let found = tx.optional::<RemoteWallet>((row(wallet),)).await?;
                    found.map(|(r,)| r).ok_or_else(Fault::not_found)
                })
            })
            .await
            .map_err(halt)?;
        let live = self.connected.live(ctx, wallet, &reference).await;
        let live = live.map_err(halt)?.ok_or_else(|| general(down()))?;
        Ok((reference, live.available))
    }

    pub(super) async fn connected_hold<W: CommitWith<DbStore, PlaceHoldResponse>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PlaceHold>,
        request: PlaceHoldRequest,
        with: &W,
    ) -> Result<PlaceHoldResponse, Halted> {
        let ProviderHoldFor::Movement(movement) = request.held_for else {
            return Err(general(GeneralError::InvalidRequest { field: "held_for" }));
        };
        if request.hold_id.is_some() || request.amount.minor_units() <= 0 {
            return Err(general(ABSENT));
        }
        let mut own = self.own(ctx, admitted, &request).await?;
        let wallet = request.wallet_id;
        if !own.stored {
            let people = confirmed(admitted);
            self.hold_at_provider(&mut own, &request, movement, people)
                .await?;
        }
        let hold_id = HoldId::from_bytes(movement.to_bytes())
            .map_err(|_| general(GeneralError::InvalidRequest { field: "held_for" }))?;
        self.finish(own, "wallet.PlaceHold", with, move |tx| {
            Box::pin(async move {
                let last = tx.optional::<LastBalance>((row(wallet),)).await?;
                let (currency, _, available, _) = last.ok_or(Fault::Damaged("balance"))?;
                let currency =
                    Currency::parse(&currency).map_err(|_| Fault::Damaged("currency"))?;
                Ok(PlaceHoldResponse {
                    hold_id,
                    available: Money::new(currency, available),
                })
            })
        })
        .await
    }

    async fn hold_at_provider(
        &self,
        own: &mut Own,
        request: &PlaceHoldRequest,
        movement: MovementId,
        people: Vec<PartyId>,
    ) -> Result<(), Halted> {
        let (wallet, amount) = (request.wallet_id, request.amount);
        let ctx = &mut own.context;
        let (reference, available) = self.present(ctx, wallet).await?;
        let change = RemoteChange::Hold {
            wallet_ref: reference,
            amount,
            expires_at: request.expires_at,
            movement,
            hold_ref: None,
        };
        let (subject, content) = (own.key.row(), change.content());
        let service = self.connected.clone();
        let ends = request.expires_at.unix_millis();
        self.connected
            .commit(ctx, "begin hold", move |tx| {
                let (service, content, people) = (service.clone(), content.clone(), people.clone());
                Box::pin(async move {
                    let step = Step {
                        subject,
                        no: 1,
                        operation: "hold",
                        content,
                    };
                    if service.record(tx, &step).await?.state != "recorded" {
                        return Ok(());
                    }
                    let run = run_row(movement);
                    if tx.optional::<HoldRead>((run,)).await?.is_some() {
                        return Err(Fault::invalid("held_for"));
                    }
                    service.wallets.wallet_not_stopped(tx, wallet).await?;
                    let payer = Use {
                        wallet: row(wallet),
                        out: true,
                        into: false,
                    };
                    service.wallets.check(tx, &[payer], &people, true).await?;
                    service.keep_live_minimum(available, amount)?;
                    let currency = amount.currency().code();
                    let params = (run, row(wallet), amount.minor_units(), currency, ends);
                    tx.optional::<HoldAsk>(params).await?;
                    Ok(())
                })
            })
            .await
            .map_err(halt)?;
        let step = Step {
            subject,
            no: 1,
            operation: "hold",
            content: change.content(),
        };
        let driven = self.connected.drive(ctx, &step, &change, None).await;
        match driven.map_err(halt)? {
            Outcome::Unknown => return Err(unknown(movement)),
            Outcome::Refused | Outcome::Denied => {
                return Err(general(GeneralError::ChangedMeanwhile));
            }
            Outcome::Done(None) => {}
            Outcome::Done(Some(answer)) => {
                let stored = self
                    .connected
                    .store_hold(ctx, (subject, 1), &change, answer);
                stored.await.map_err(halt)?;
            }
        }
        let hold = self.connected.hold(ctx, movement).await.map_err(halt)?;
        if hold.state == "active" {
            self.connected.balance(ctx, wallet).await.map_err(halt)?;
            return Ok(());
        }
        let alerted = self.connected.alert(ctx, movement, "hold_not_proven");
        alerted.await.map_err(halt)?;
        let released = self.connected.release_and_fail(ctx, movement, "WLT-1060");
        released.await.map_err(halt)?;
        Err(halt(WalletError::HoldNotProven.into()))
    }
}
