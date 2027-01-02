// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Clearing (`CRD-045`, `CRD-047`): what the scheme cleared is recorded once and booked, and
//! is never refused for want of money. What cannot be read is not booked on a guess.

use kit_contract::Admitted;
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_ids::PartyId;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::authorise::{Authorisation, give_up, spend_single_use, store};
use crate::module::{CardModule, clean, connector, transaction};
use crate::ports::{BookKind, Booked, Booking};
use crate::queries::{
    ClearingBooked, DueClearings, FindAuthorisation, FindClearing, InsertClearing,
};
use crate::reversal::amount_of;
use crate::standin::hold_key;
use crate::store::{Fault, Once, Row, by_reference, lock, message};
use crate::{HandleClearingRequest, HandleClearingResponse, op};

/// The row of a clearing.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Clearing {
    #[serde(default)]
    connector: String,
    #[serde(default, rename = "clearing_ref")]
    reference: String,
    card_id: String,
    authorisation_id: Option<String>,
    amount_minor: i64,
    on_hold_minor: i64,
    release_minor: i64,
}

/// One clearing that is still to be booked.
struct Due {
    clearing: Clearing,
    movement: Option<String>,
    hold: Option<String>,
    cash: bool,
}

/// What a clearing does to its authorisation: the part on the hold and the part of the hold
/// that is released after it.
fn apply(a: &mut Authorisation, amount: i64, last: bool, tolerance: u32) -> (i64, i64, bool) {
    if a.state == "held" {
        let spoken = a.reversed_minor.saturating_add(a.cleared_minor);
        let open = a.billing_minor.saturating_sub(spoken).max(0);
        let extra = i128::from(a.billing_minor)
            .saturating_mul(i128::from(tolerance))
            .checked_div(100)
            .unwrap_or(0);
        let extra = i64::try_from(extra).unwrap_or(i64::MAX);
        let ceiling = a.billing_minor.saturating_add(extra).saturating_sub(spoken);
        let on_hold = amount.min(ceiling.max(0));
        let release = if last {
            open.saturating_sub(on_hold).max(0)
        } else {
            0
        };
        if last {
            "cleared".clone_into(&mut a.state);
        }
        a.cleared_minor = a.cleared_minor.saturating_add(amount);
        return (on_hold, release, on_hold < amount);
    }
    let unexpected = match a.state.as_str() {
        "expired" => {
            if last {
                "cleared".clone_into(&mut a.state);
            }
            false
        }
        // The processor cleared before the stand-in report was booked.
        "deciding" => {
            "cleared".clone_into(&mut a.state);
            false
        }
        _ => a.prebooked_minor == 0,
    };
    a.cleared_minor = a.cleared_minor.saturating_add(amount);
    (0, 0, unexpected)
}

impl CardModule {
    pub(crate) async fn clear(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::HandleClearing>,
        request: HandleClearingRequest,
    ) -> Result<HandleClearingResponse, Fault> {
        let written = clean(&request)?;
        let once = Once::of(admitted, &written)?;
        let (module, processor) = (self.clone(), connector(admitted));
        let content = written.to_string();
        let answer = transaction(&self.boundaries, ctx, "card.HandleClearing", move |tx| {
            let (module, once, processor) = (module.clone(), once.clone(), processor.clone());
            let (request, content) = (request.clone(), content.clone());
            Box::pin(async move {
                if let Some(first) = once.answered::<HandleClearingResponse>(tx).await? {
                    return Ok(first);
                }
                module
                    .record_clearing(tx, &processor, &request, &content)
                    .await?;
                once.answer(tx, message(json!({ "accepted": true }))?).await
            })
        })
        .await?;
        // It is recorded; what cannot be booked now stays due.
        let _ = self.book_clearings(ctx).await;
        Ok(answer)
    }

    async fn record_clearing(
        &self,
        tx: &mut Tx<'_>,
        processor: &str,
        request: &HandleClearingRequest,
        content: &str,
    ) -> Result<(), Fault> {
        let id = by_reference(tx, processor, request.card_ref.as_str()).await?;
        let row = lock(tx, &id).await?;
        let reference = request.clearing_ref.as_str();
        let found = tx
            .optional::<FindClearing>((processor, reference, content))
            .await?;
        if let Some((same,)) = found {
            if same {
                return Ok(());
            }
            self.parts.alerts.raise("card.clearingChanged", &row.id);
            return Err(GeneralError::InvalidRequest {
                field: "clearing_ref",
            }
            .into());
        }
        let amount = request.billing_amount.minor_units();
        let currency = request.billing_amount.currency().code();
        if row.kind != "wallet" || currency != row.currency || amount <= 0 {
            self.parts.alerts.raise("card.clearingUnreadable", &row.id);
            return Err(GeneralError::InvalidRequest {
                field: "billing_amount",
            }
            .into());
        }
        let found = self.cleared_of(tx, &row, processor, request).await?;
        let mut clearing = Clearing {
            connector: processor.to_owned(),
            reference: reference.to_owned(),
            card_id: row.id.clone(),
            authorisation_id: None,
            amount_minor: amount,
            on_hold_minor: 0,
            release_minor: 0,
        };
        if let Some(mut a) = found {
            let last = request.last_of_authorisation;
            // What a stand-in report has booked is not booked again.
            let covered = amount.min(a.prebooked_minor);
            a.prebooked_minor = a.prebooked_minor.saturating_sub(covered);
            let rest = amount.saturating_sub(covered);
            clearing.authorisation_id = Some(a.id.clone());
            clearing.amount_minor = rest;
            if rest > 0 {
                let tolerance = self.settings().clearing_tolerance;
                let (on_hold, release, odd) = apply(&mut a, rest, last, tolerance);
                (clearing.on_hold_minor, clearing.release_minor) = (on_hold, release);
                if odd {
                    self.parts.alerts.raise("card.clearingUnexpected", &row.id);
                }
            }
            store(tx, &a).await?;
            if a.state == "cleared" {
                spend_single_use(tx, &row.id, self.now_ms()).await?;
            }
        }
        let text = serde_json::to_string(&clearing).map_err(|_| Fault::Damaged("clearing"))?;
        tx.run::<InsertClearing>((processor, reference, content, &text))
            .await?;
        let of = clearing.authorisation_id.as_deref();
        crate::foreign::keep(tx, &row, (processor, of), request, self.now_ms()).await
    }

    /// The authorisation that a clearing names, if it is one of this card.
    async fn cleared_of(
        &self,
        tx: &mut Tx<'_>,
        row: &Row,
        processor: &str,
        request: &HandleClearingRequest,
    ) -> Result<Option<Authorisation>, Fault> {
        let Some(named) = &request.authorisation_ref else {
            return Ok(None);
        };
        let found = tx
            .optional::<FindAuthorisation>((processor, named.as_str(), ""))
            .await?;
        let found = found.map(|f| Authorisation::read(&f.0)).transpose()?;
        let Some(mut a) = found.filter(|a| a.card_id == row.id) else {
            self.parts.alerts.raise("card.clearingUnmatched", &row.id);
            return Ok(None);
        };
        if a.state == "deciding" && !a.stand_in {
            give_up(tx, &mut a, "system").await?;
        }
        Ok(Some(a))
    }

    /// Books every recorded clearing that is not booked yet.
    pub(crate) async fn book_clearings(&self, ctx: &mut Context) -> Result<(), Fault> {
        let found = transaction(&self.boundaries, ctx, "card.Sweep", |tx| {
            Box::pin(async move { Ok(tx.all::<DueClearings>(()).await?) })
        })
        .await?;
        for (text, movement, authorisation, stand_in, cash) in found {
            let clearing: Clearing =
                serde_json::from_str(&text).map_err(|_| Fault::Damaged("clearing"))?;
            let hold = authorisation.map(|id| hold_key(&id, stand_in));
            let due = Due {
                clearing,
                movement,
                hold,
                cash,
            };
            self.book_clearing(ctx, due).await?;
        }
        Ok(())
    }

    async fn book_clearing(&self, ctx: &mut Context, due: Due) -> Result<(), Fault> {
        let c = &due.clearing;
        let row = self.card_now(ctx, &c.card_id).await?;
        let key = format!("{}:{}", c.connector, c.reference);
        let further = c.amount_minor.saturating_sub(c.on_hold_minor);
        let mut short = Vec::new();
        for (part, minor, hold) in [
            ("hold", c.on_hold_minor, due.hold.clone()),
            ("more", further, None),
        ] {
            if minor <= 0 {
                continue;
            }
            let booking = Booking {
                key: format!("{key}:{part}"),
                kind: BookKind::Clearing,
                card: row.card_id()?,
                holder: PartyId::parse(&row.holder).map_err(|_| Fault::Damaged("holder"))?,
                funding: row.funding_ref.clone(),
                amount: amount_of(&row.currency, minor)?,
                cash: due.cash,
                movement: due.movement.clone(),
                hold,
            };
            match self.parts.money.book(&booking).await {
                Booked::Done { shortfall, .. } if (0..=minor).contains(&shortfall) => {
                    short.push((booking.key, shortfall));
                }
                Booked::Done { .. } => {
                    self.parts.alerts.raise("card.bookingAnswer", &row.id);
                    return Ok(());
                }
                Booked::Unconfirmed => return Ok(()),
            }
        }
        if let Some(movement) = due.movement.as_deref().filter(|_| c.release_minor > 0) {
            let amount = amount_of(&row.currency, c.release_minor)?;
            let release = format!("{key}:rest");
            if !self.parts.money.release(movement, amount, &release).await {
                return Ok(());
            }
        }
        let (module, clearing) = (self.clone(), due.clearing);
        transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let (module, c, short) = (module.clone(), clearing.clone(), short.clone());
            Box::pin(async move {
                let row = lock(tx, &c.card_id).await?;
                for (source, minor) in short {
                    let of = c.authorisation_id.as_deref();
                    module.owe(tx, &row, of, &source, minor).await?;
                }
                tx.run::<ClearingBooked>((&c.connector, &c.reference))
                    .await?;
                Ok(())
            })
        })
        .await
    }
}
