// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What comes from outside the operations: agreements, news about a counterparty, the end of a
//! contract, and the jobs of the schedule and of the restart.

use kit_db::Context;
use kit_flow::{Boundary, Moment};
use kit_ids::Instant;
use serde_json::json;

use crate::fault::{Fault, down, not_found};
use crate::module::{SettlementModule, cause, rows, told_held};
use crate::ports::{Outside, Standing};
use crate::queries::{
    Counterparty, EndContract, HoldAll, KeepAccount, LastVersion, LockCounterparty, PutAgreement,
    PutCounterparty, Suspend, Waiting,
};
use crate::{SettlementBatchKind, SettlementError};

/// The terms of an agreement as a document or an event of the owner module names them.
#[derive(Debug, Clone)]
#[expect(missing_docs, reason = "the fields of `agreement`, settlement.md 2.1")]
pub struct Agreement {
    pub agreement_id: String,
    pub counterparty: String,
    pub currency: String,
    pub party_id: String,
    pub account_id: String,
    pub profile: String,
    pub schedule: String,
    pub delay_days: i32,
    pub minimum: i64,
    pub reserve_share: i32,
    pub reserve_days: i32,
    pub reserve_max: i64,
    pub to_wallet: bool,
    pub destination_id: Option<String>,
    pub instant: bool,
    /// The float that an agent has agreed to keep (`settlement.agentCeiling`).
    pub float_ceiling: Option<i64>,
    pub valid_from: Instant,
}

/// Why an agreement is refused (`WLT-1256`), with the entry that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refused(pub &'static str);

/// What a run of a job has left open.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Resumed {
    /// Batches that were looked at.
    pub seen: usize,
    /// Batches for which a part gave no answer; the next run takes them again.
    pub left: usize,
}

impl<O: Outside> SettlementModule<O> {
    /// The entry of an agreement that does not pass (`STL-002`).
    async fn faulty(&self, a: &Agreement) -> Result<Option<&'static str>, Fault> {
        let terms = self.outside.terms(&a.currency).await.ok_or_else(down)?;
        if self.outside.standing(&a.counterparty).await == Standing::Unknown {
            return Ok(Some("counterparty"));
        }
        if !self
            .outside
            .scheduled(&a.schedule, terms.schedule_days)
            .await
        {
            return Ok(Some("schedule"));
        }
        let bounds = [
            ("delay_days", (0..=30).contains(&a.delay_days)),
            ("minimum", a.minimum >= 0),
            ("reserve_share", (0..=1_000_000).contains(&a.reserve_share)),
            ("reserve_days", (0..=365).contains(&a.reserve_days)),
            ("reserve_max", a.reserve_max >= 0),
            ("destination_id", !a.to_wallet || a.destination_id.is_some()),
            (
                "float_ceiling",
                a.float_ceiling.is_none_or(|c| c >= 0 && !a.to_wallet),
            ),
        ];
        if let Some((entry, _)) = bounds.iter().find(|(_, fits)| !fits) {
            return Ok(Some(entry));
        }
        if let (false, Some(id)) = (a.to_wallet, &a.destination_id) {
            let entry = self.outside.destination(id).await.map_err(|_| down())?;
            let ours = entry.is_some_and(|e| {
                e.counterparty == a.counterparty && e.party_id == a.party_id && !e.ended
            });
            if !ours {
                return Ok(Some("destination_id"));
            }
        }
        Ok(None)
    }

    /// Takes over an agreement or a new version of it. The batch that is open keeps its
    /// version; the next cut-off closes it with the lines before `valid_from` (`STL-001`).
    ///
    /// # Errors
    /// `Ok(Err(entry))` for a document that fails a check; nothing is stored then.
    pub async fn put_agreement(
        &self,
        ctx: &mut Context,
        agreement: &Agreement,
    ) -> Result<Result<i32, Refused>, SettlementError> {
        self.store_agreement(ctx, agreement)
            .await
            .map_err(|_| SettlementError::AgreementInvalid)
    }

    async fn store_agreement(
        &self,
        ctx: &mut Context,
        a: &Agreement,
    ) -> Result<Result<i32, Refused>, Fault> {
        if let Some(entry) = self.faulty(a).await? {
            return Ok(Err(Refused(entry)));
        }
        let boundary = Boundary::new("settlement.StoreAgreement", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause("settlement.PutAgreement"), |tx| {
            Box::pin(async move {
                let pair = (a.counterparty.as_str(), a.currency.as_str());
                let row = (pair.0, pair.1, a.agreement_id.as_str());
                let row = (
                    row.0,
                    row.1,
                    row.2,
                    a.party_id.as_str(),
                    a.account_id.as_str(),
                );
                tx.run::<PutCounterparty>(row).await?;
                let found = tx.optional::<LockCounterparty>(pair).await?;
                let (party, account, agreement, ..) = found.ok_or_else(not_found)?;
                // One agreement for a counterparty and currency, with one party and account.
                if agreement != a.agreement_id || party != a.party_id || account != a.account_id {
                    return Ok::<_, Fault>(Err(Refused("counterparty")));
                }
                let last = tx.optional::<LastVersion>((agreement.as_str(),)).await?;
                let version = last.map_or(0, |r| r.0).saturating_add(1);
                let doc = json!({"profile": a.profile, "schedule": a.schedule,
                    "delayDays": a.delay_days, "minimum": a.minimum,
                    "reserveShare": a.reserve_share, "reserveDays": a.reserve_days,
                    "reserveMax": a.reserve_max,
                    "payTo": if a.to_wallet { "wallet" } else { "account" },
                    "destinationId": a.destination_id, "instant": a.instant,
                    "floatCeiling": a.float_ceiling});
                let doc = doc.to_string();
                let from = a.valid_from.unix_millis();
                let row = (agreement.as_str(), version, from, doc.as_str());
                tx.run::<PutAgreement>(row).await?;
                if let (false, Some(id)) = (a.to_wallet, &a.destination_id) {
                    tx.run::<KeepAccount>((pair.0, id.as_str(), party.as_str()))
                        .await?;
                }
                Ok(Ok(version))
            })
        })
        .await
    }

    /// The cut-off of the schedule: builds the batch and submits its payout. After the end of
    /// the contract the batch is `closing` and no minimum holds it back (`STL-030`).
    ///
    /// # Errors
    /// A part gave no answer; nothing is stored then, and the job runs again.
    pub async fn cut_off(
        &self,
        ctx: &mut Context,
        counterparty: &str,
        currency: &str,
    ) -> Result<Option<String>, SettlementError> {
        let run = async {
            let row = rows!(ctx, Counterparty, (counterparty, currency))?.pop();
            let ended = row.ok_or_else(not_found)?.4;
            let kind = if ended {
                SettlementBatchKind::Closing
            } else {
                SettlementBatchKind::Regular
            };
            let closed = self.close(ctx, counterparty, currency, kind, None).await?;
            if let Some(id) = &closed {
                self.settle(ctx, id).await?;
            }
            Ok::<_, Fault>(closed)
        };
        run.await.map_err(|_| SettlementError::BatchState)
    }

    /// The contract has ended: the next cut-off pays the rest as `closing`.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn end_contract(
        &self,
        ctx: &mut Context,
        counterparty: &str,
        currency: &str,
    ) -> Result<(), SettlementError> {
        let boundary = Boundary::new("settlement.EndContract", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause("settlement.EndContract"), |tx| {
            Box::pin(async move {
                tx.run::<EndContract>((counterparty, currency)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
        .map_err(|_| SettlementError::BatchState)
    }

    /// `merchant.statusChanged`. A suspension holds every batch that is not yet `paying`
    /// (`STL-026`). The end of one releases nothing: only two staff do.
    ///
    /// # Errors
    /// The database did not do the work; the event is delivered again.
    pub async fn status_changed(
        &self,
        ctx: &mut Context,
        counterparty: &str,
        suspended: bool,
    ) -> Result<(), SettlementError> {
        // An event that lifts a suspension is believed only if the owner module says so.
        if !suspended && self.outside.standing(counterparty).await != Standing::Active {
            return Ok(());
        }
        let boundary = Boundary::new("settlement.StatusChanged", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause("settlement.StatusChanged"), |tx| {
            Box::pin(async move {
                tx.run::<Suspend>((counterparty, suspended)).await?;
                if suspended {
                    for (id,) in tx.all::<HoldAll>((counterparty,)).await? {
                        told_held(tx, &id, "suspended").await?;
                    }
                }
                Ok::<_, Fault>(())
            })
        })
        .await
        .map_err(|_| SettlementError::BatchState)
    }

    /// `movement` reports a payout that came back.
    ///
    /// # Errors
    /// The database did not do the work; the event is delivered again.
    pub async fn payout_returned(
        &self,
        ctx: &mut Context,
        movement_id: &str,
    ) -> Result<(), SettlementError> {
        self.returned(ctx, movement_id)
            .await
            .map_err(|_| SettlementError::BatchState)
    }

    /// After a restart and on a timer: every approved, paying or failed batch goes on, in the order of
    /// the cut-offs (`STL-092`), each once.
    ///
    /// # Errors
    /// The list cannot be read.
    pub async fn resume(&self, ctx: &mut Context) -> Result<Resumed, SettlementError> {
        let mut done = Resumed::default();
        // The ends of accounts first: the register of the guard has to know them.
        let ends = self.finish_ends(ctx).await;
        done.left = ends.map_err(|_| SettlementError::BatchState)?;
        let (mut after, mut last) = (0_i64, String::new());
        loop {
            let rows = rows!(ctx, Waiting, (after, last.as_str()));
            let rows = rows.map_err(|_: Fault| SettlementError::BatchState)?;
            let Some((id, _)) = rows.last() else {
                return Ok(done);
            };
            let found = crate::module::load(ctx, id).await;
            let found = found.ok().flatten().ok_or(SettlementError::BatchState)?;
            after = found.batch.cut_at.map_or(after, Instant::unix_millis);
            last.clone_from(id);
            for (id, _) in &rows {
                done.seen = done.seen.saturating_add(1);
                if self.settle(ctx, id).await.is_err() {
                    done.left = done.left.saturating_add(1);
                }
            }
        }
    }
}
