// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The amount kept at a receiver (trust.md §4.6). `risk` keeps and frees it; this module asks
//! and notes, and the database checks every condition.

use kit_contract::{Admitted, Declared};
use kit_db::{RowId, Tx};
use kit_ids::{ApprovalId, DeviceId, SessionId, WalletId};
use kit_money::{Currency, Money};

use crate::change::{Given, spend};
use crate::fault::Fault;
use crate::module::{TrustModule, party_of};
use crate::ports::Ports;
use crate::queries::{
    ArmKeeps, AskKeep, EndKeepStep, RearmRelease, RecordKept, ReleaseKept, ReportKept,
};
use crate::report::{Payment, keep_steps, seconds};
use crate::report_plan::step;
use crate::report_ports::{KeepAsk, KeepRules};
use crate::report_run::Found;
use crate::report_view::{KeptRow, report_id};
use crate::tell::tell;
use crate::{TrustAmountKept, TrustAmountReleased, TrustEvent};

/// Whether keeping was asked for, and on what grounds.
pub(crate) enum Keep {
    No,
    /// Asked, and nothing is kept: the reason that the step shows.
    Refused(&'static str),
    Confirmed(Given, KeepRules),
}

/// Asks for every payment whose conditions hold, and shows of each what came of it.
pub(crate) async fn ask_keep(
    tx: &mut Tx<'_>,
    report: RowId,
    payments: &[Payment],
    keep: &Keep,
) -> Result<(), Fault> {
    let mut wanted: Vec<RowId> = payments.iter().map(|p| p.0).collect();
    wanted.sort_unstable_by_key(|id| *id.as_bytes());
    wanted.dedup();
    let (asked, reason) = match keep {
        Keep::No => return Ok(()),
        Keep::Refused(reason) => (Vec::new(), *reason),
        Keep::Confirmed(given, rules) => {
            let known = tx.all::<ReportKept>((&[report][..],)).await?;
            // The same request again: it was asked already.
            if known.iter().any(|k| k.3 == given.approval) {
                return Ok(());
            }
            spend(tx, given, "report_keep").await?;
            let small = |n: i64| i32::try_from(n).map_err(|_| Fault::Damaged("setting"));
            let params = (
                report,
                &wanted[..],
                given.approval,
                &*given.content,
                &*given.request,
                given.device,
                given.session,
                small(seconds(rules.window)?)?,
                small(seconds(rules.time)?)?,
                small(rules.per_reporter.into())?,
            );
            (tx.all::<AskKeep>(params).await?, "conditions_not_met")
        }
    };
    let asked: Vec<RowId> = asked.iter().map(|a| a.0).collect();
    tx.run::<ArmKeeps>((report, &asked[..])).await?;
    let steps: Vec<_> = wanted
        .iter()
        .filter(|movement| !asked.contains(movement))
        .map(|movement| step("keep", movement.as_bytes(), "not_possible", Some(reason)))
        .collect();
    keep_steps(tx, report, &steps).await
}

pub(crate) fn amount_of(minor: i64, currency: &str) -> Result<Money, Fault> {
    let currency = Currency::parse(currency).map_err(|_| Fault::Damaged("currency"))?;
    Ok(Money::new(currency, minor))
}

pub(crate) fn keep_ask(row: &KeptRow) -> Result<KeepAsk, Fault> {
    let bad = |_| Fault::Damaged("kept");
    let (_, _, _, approval, content, request, device, session, wallet) = row;
    let device = device.map(|d| DeviceId::from_bytes(*d.as_bytes()));
    Ok(KeepAsk {
        wallet: WalletId::from_bytes(*wallet.as_bytes()).map_err(bad)?,
        approval: ApprovalId::from_bytes(*approval.as_bytes()).map_err(bad)?,
        content: content.clone(),
        request: request.clone(),
        device: device.transpose().map_err(bad)?,
        session: SessionId::from_bytes(*session.as_bytes()).map_err(bad)?,
    })
}

/// What an ended step means for the money, with the event for the receiver. The event names
/// nothing of who reported.
pub(crate) async fn record_money(
    tx: &mut Tx<'_>,
    (report, step_name, movement): (RowId, &str, RowId),
    found: &Found,
) -> Result<(), Fault> {
    if step_name == "keep"
        && let Some((restriction, amount, ends_at)) = found.kept
    {
        let params = (
            report,
            movement,
            amount.minor_units(),
            amount.currency().code(),
            restriction,
            ends_at,
        );
        let Some((receiver,)) = tx.optional::<RecordKept>(params).await? else {
            // The report does not hold it any more, or `risk` kept more or longer than
            // allowed: whatever is held is freed.
            tx.run::<RearmRelease>((report, movement)).await?;
            return Ok(());
        };
        let receiver = party_of(receiver)?;
        let event = TrustEvent::AmountKept(TrustAmountKept {
            report_id: report_id(report)?,
            receiver_party_id: receiver,
            amount,
            ends_at: ends_at.0,
        });
        return tell(tx, receiver, event).await;
    }
    // Nothing was kept where `risk` says that it cannot be; a release frees what was.
    let over = step_name == "keep" && found.state == "not_possible"
        || step_name == "release" && found.state == "done";
    if !over {
        return Ok(());
    }
    // What is freed is not asked to be kept any more.
    tx.run::<EndKeepStep>((report, movement)).await?;
    let released = tx.optional::<ReleaseKept>((report, movement)).await?;
    if let Some((receiver, Some(minor), Some(currency), Some(ends_at))) = released {
        let receiver = party_of(receiver)?;
        let event = TrustEvent::AmountReleased(TrustAmountReleased {
            report_id: report_id(report)?,
            receiver_party_id: receiver,
            amount: amount_of(minor, &currency)?,
            ends_at: ends_at.0,
        });
        tell(tx, receiver, event).await?;
    }
    Ok(())
}

impl<P: Ports> TrustModule<P> {
    /// Keeping needs `approve` over exactly this request (`WLT-0012` without). Where nothing
    /// can be kept the report is taken all the same.
    pub(crate) async fn keep_wanted<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        request: &O::Request,
        wanted: bool,
    ) -> Result<Keep, Fault> {
        if !wanted {
            return Ok(Keep::No);
        }
        let given = match self.confirmation(admitted, request).await {
            Ok(given) => given,
            // Unknown is no yes: nothing is kept, and the report goes on.
            Err(Fault::General(kit_errors::GeneralError::DependencyUnavailable { .. })) => {
                return Ok(Keep::Refused("confirmation_unknown"));
            }
            Err(fault) => return Err(fault),
        };
        Ok(match self.report_settings().await.keep {
            Some(rules) => Keep::Confirmed(given, rules),
            None => Keep::Refused("keeping_off"),
        })
    }
}
