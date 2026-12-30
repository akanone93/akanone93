// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What takes an amount back: reversals of the processor (`CRD-044`), an approval that came
//! too late and authorisations that nobody decided (`CRD-042`).

use std::sync::Arc;

use kit_contract::Admitted;
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_money::{Currency, Money};
use serde_json::json;

use crate::authorise::{
    Authorisation, database_now, give_up, locked, spend_single_use, store, tell_refused,
};
use crate::module::{CardModule, clean, connector, transaction};
use crate::ports::Alerts;
use crate::queries::{InsertReversal, ReversalSent};
use crate::store::{Fault, Once, message};
use crate::{HandleReversalRequest, HandleReversalResponse, op};

impl CardModule {
    pub(crate) async fn reverse(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::HandleReversal>,
        request: HandleReversalRequest,
    ) -> Result<HandleReversalResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        let processor = connector(admitted);
        let (now, module) = (self.now_ms(), self.clone());
        let answer = transaction(&self.boundaries, ctx, "card.HandleReversal", move |tx| {
            let (once, processor, request) = (once.clone(), processor.clone(), request.clone());
            let alerts = Arc::clone(&module.parts.alerts);
            Box::pin(async move {
                if let Some(first) = once.answered::<HandleReversalResponse>(tx).await? {
                    return Ok(first);
                }
                apply_reversal(tx, &*alerts, &processor, &request, now).await?;
                once.answer(tx, message(json!({ "accepted": true }))?).await
            })
        })
        .await?;
        self.release_reversed(ctx).await?;
        self.void_open(ctx).await?;
        Ok(answer)
    }

    /// Takes back an approval that was not sent in time, unless a repeat was already told yes.
    /// `true` says that nothing is to be held for it.
    pub(crate) async fn revoke(
        &self,
        ctx: &mut Context,
        authorisation: &Authorisation,
    ) -> Result<bool, Fault> {
        let processor = authorisation.connector.clone();
        let reference = authorisation.processor_ref.clone();
        let now = self.now_ms();
        transaction(
            &self.boundaries,
            ctx,
            "card.HandleAuthorisation",
            move |tx| {
                let (processor, reference) = (processor.clone(), reference.clone());
                Box::pin(async move {
                    let (_, mut a) = locked(tx, &processor, &reference).await?;
                    if a.state == "deciding" {
                        give_up(tx, &mut a, "system").await?;
                        return Ok(true);
                    }
                    if a.state != "held" || a.told {
                        return Ok(["refused", "reversed"].contains(&a.state.as_str()));
                    }
                    "reversed".clone_into(&mut a.state);
                    a.reversed_minor = a.billing_minor;
                    a.reason = Some("system".to_owned());
                    a.void_unsent = true;
                    store(tx, &a).await?;
                    tell_refused(tx, &a).await?;
                    spend_single_use(tx, &a.card_id, now).await?;
                    Ok(true)
                })
            },
        )
        .await
    }
}

/// Releases a part of a hold, once for each reversal (`CRD-044`).
async fn apply_reversal(
    tx: &mut Tx<'_>,
    alerts: &dyn Alerts,
    processor: &str,
    request: &HandleReversalRequest,
    now: i64,
) -> Result<(), Fault> {
    let (_, mut a) = locked(tx, processor, request.authorisation_ref.as_str()).await?;
    if a.state == "deciding" {
        return give_up(tx, &mut a, "system").await;
    }
    if a.state != "held" {
        // What a stand-in report has booked is given back by staff, not on a guess.
        if a.prebooked_minor > 0 {
            alerts.raise("card.reversalAfterBooking", &a.card_id);
        }
        return Ok(());
    }
    let amount = request.amount;
    let currency = amount.currency().code();
    let left = a.billing_minor.saturating_sub(a.reversed_minor);
    let left = left.saturating_sub(a.cleared_minor).max(0);
    let part = if currency == a.currency && amount.minor_units() > 0 {
        amount.minor_units().min(left)
    } else if currency == a.amount_currency && amount.minor_units() == a.amount_minor {
        left
    } else {
        return Err(GeneralError::InvalidRequest { field: "amount" }.into());
    };
    let once = (
        processor,
        request.reversal_ref.as_str(),
        &*a.id,
        part,
        false,
    );
    if tx.run::<InsertReversal>(once).await? == 0 {
        return Ok(());
    }
    a.reversed_minor = a.reversed_minor.saturating_add(part);
    if a.reversed_minor == a.billing_minor {
        "reversed".clone_into(&mut a.state);
    } else if a.reversed_minor.saturating_add(a.cleared_minor) >= a.billing_minor {
        "cleared".clone_into(&mut a.state);
    }
    store(tx, &a).await?;
    if a.state != "held" {
        spend_single_use(tx, &a.card_id, now).await?;
    }
    Ok(())
}

/// The text of a `UUID`.
pub(crate) fn uuid(bytes: [u8; 16]) -> String {
    let text = format!("{:032x}", u128::from_be_bytes(bytes));
    let part = |from: usize, to: usize| text.get(from..to).unwrap_or_default();
    [
        part(0, 8),
        part(8, 12),
        part(12, 16),
        part(16, 20),
        part(20, 32),
    ]
    .join("-")
}

pub(crate) fn amount_of(currency: &str, minor: i64) -> Result<Money, Fault> {
    let currency = Currency::parse(currency).map_err(|_| Fault::Damaged("currency"))?;
    Ok(Money::new(currency, minor))
}

/// Notes that nothing is held any more.
pub(crate) async fn voided(tx: &mut Tx<'_>, mut a: Authorisation) -> Result<(), Fault> {
    a.void_unsent = false;
    store(tx, &a).await
}

pub(crate) async fn reversal_sent(
    tx: &mut Tx<'_>,
    processor: &str,
    reference: &str,
) -> Result<(), Fault> {
    tx.run::<ReversalSent>((processor, reference)).await?;
    Ok(())
}

/// Ends a hold by time: the money is to be released and a single-use card is over.
pub(crate) async fn expire(
    tx: &mut Tx<'_>,
    processor: &str,
    reference: &str,
    now: i64,
) -> Result<(), Fault> {
    let (_, mut a) = locked(tx, processor, reference).await?;
    if a.state != "held" || a.hold_expires_ms.is_none_or(|at| at > now) {
        return Ok(());
    }
    "expired".clone_into(&mut a.state);
    a.void_unsent = true;
    store(tx, &a).await?;
    spend_single_use(tx, &a.card_id, now).await
}

/// Ends an authorisation that nobody has decided in time.
pub(crate) async fn overdue(
    tx: &mut Tx<'_>,
    id: &str,
    processor: &str,
    reference: &str,
) -> Result<(), Fault> {
    let (_, mut a) = locked(tx, processor, reference).await?;
    if a.id == id && a.state == "deciding" && database_now(tx).await? > a.deadline_ms {
        give_up(tx, &mut a, "system").await?;
    }
    Ok(())
}
