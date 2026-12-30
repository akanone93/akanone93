// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the processor decided alone (`CRD-049`, `CRD-050`): recorded when it is reported and
//! booked in the order of the decisions.

use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_ids::{Instant, PartyId};
use serde_json::Value;

use crate::HandleAuthorisationResponse;
use crate::authorise::{Asked, Authorisation, hold_lifetime, local_day, locked, store};
use crate::module::{CardModule, transaction};
use crate::ports::{BookKind, Booked, Booking, Payment, Reserved};
use crate::queries::{FindAuthorisation, InsertAuthorisation, PendingStandIns, Spent};
use crate::reversal::amount_of;
use crate::store::{Fault, by_reference, lock};

/// The key under which the money of an authorisation is held. A stand-in has its own, so that
/// an earlier release of a late hold cannot take it.
pub(crate) fn hold_key(id: &str, stand_in: bool) -> String {
    if stand_in {
        format!("{id}:standin")
    } else {
        id.to_owned()
    }
}

impl CardModule {
    pub(crate) async fn stand_in(
        &self,
        ctx: &mut Context,
        asked: Asked,
    ) -> Result<HandleAuthorisationResponse, Fault> {
        let decided = asked.request.decided_at.as_ref();
        let decided = decided.and_then(|at| Instant::parse(&at.to_string()).ok());
        let decided = decided.map(Instant::unix_millis);
        let Some(decided) = decided.filter(|at| *at <= self.now_ms()) else {
            return Err(GeneralError::InvalidRequest {
                field: "decided_at",
            }
            .into());
        };
        let module = self.clone();
        transaction(
            &self.boundaries,
            ctx,
            "card.HandleAuthorisation",
            move |tx| {
                let (module, asked) = (module.clone(), asked.clone());
                Box::pin(async move { module.record_stand_in(tx, &asked, decided).await })
            },
        )
        .await
    }

    async fn record_stand_in(
        &self,
        tx: &mut Tx<'_>,
        asked: &Asked,
        decided: i64,
    ) -> Result<HandleAuthorisationResponse, Fault> {
        let request = &asked.request;
        if let Some(first) = asked.once.answered(tx).await? {
            return Ok(first);
        }
        let id = by_reference(tx, &asked.processor, request.card_ref.as_str()).await?;
        let row = lock(tx, &id).await?;
        let billing = request.billing_amount;
        let readable = row.kind == "wallet"
            && billing.currency().code() == row.currency
            && billing.minor_units() > 0;
        let reference = request.authorisation_ref.as_str();
        let found = tx
            .optional::<FindAuthorisation>((&asked.processor, reference, &asked.hashed))
            .await?;
        let found = found
            .map(|(text, same)| Ok::<_, Fault>((Authorisation::read(&text)?, same)))
            .transpose()?;
        let mut a = self.new_authorisation(tx, &row, asked).await?;
        let day = local_day(&self.settings().time_zone, decided)?;
        a.stand_in = true;
        a.decided_ms = decided;
        day.clone_into(&mut a.day);
        a.month = day.get(..7).unwrap_or_default().to_owned();
        let answer = match found {
            // The same report again.
            Some((first, true)) => first.answer()?,
            // It was refused or left open here, and the processor decided alone.
            Some((mut first, false))
                if readable
                    && ["refused", "deciding"].contains(&first.state.as_str())
                    && !first.stand_in
                    && first.card_id == row.id
                    && first.billing_minor == billing.minor_units() =>
            {
                self.check_stand_in(tx, &row, &a).await?;
                first.stand_in = true;
                first.decided_ms = decided;
                first.reason = None;
                "deciding".clone_into(&mut first.state);
                store(tx, &first).await?;
                first.answer()?
            }
            // We had approved it: the money is held already.
            Some((first, false))
                if first.state == "held" && first.billing_minor == billing.minor_units() =>
            {
                first.answer()?
            }
            None if readable => {
                self.check_stand_in(tx, &row, &a).await?;
                let text = serde_json::to_string(&a);
                let text = text.map_err(|_| Fault::Damaged("authorisation"))?;
                tx.run::<InsertAuthorisation>((&text, &asked.hashed))
                    .await?;
                a.answer()?
            }
            _ => {
                self.parts.alerts.raise("card.standInUnreadable", &row.id);
                return Err(GeneralError::InvalidRequest { field: "stand_in" }.into());
            }
        };
        asked.once.answer(tx, answer).await
    }

    /// A report outside what the processor was allowed is booked all the same, and looked at.
    async fn check_stand_in(
        &self,
        tx: &mut Tx<'_>,
        row: &crate::store::Row,
        a: &Authorisation,
    ) -> Result<(), Fault> {
        let settings = self.settings();
        if row.state != "active" {
            self.parts
                .alerts
                .raise("card.standInOnStoppedCard", &row.id);
        }
        let spent = tx.optional::<Spent>((&row.id, &a.month, &a.day)).await?;
        let day = spent.map_or(0, |s| s.0).saturating_add(a.billing_minor);
        if a.billing_minor > settings.stand_in_payment_max || day > settings.stand_in_day_max {
            self.parts.alerts.raise("card.standInAboveLimit", &row.id);
        }
        Ok(())
    }

    /// Books the stand-in reports, oldest decision first. One that gets no answer stops the
    /// run, so that none overtakes it.
    pub(crate) async fn book_stand_ins(&self, ctx: &mut Context) -> Result<(), Fault> {
        let found = transaction(&self.boundaries, ctx, "card.Sweep", |tx| {
            Box::pin(async move { Ok(tx.all::<PendingStandIns>(()).await?) })
        })
        .await?;
        for (text,) in found {
            if !self.book_stand_in(ctx, Authorisation::read(&text)?).await? {
                break;
            }
        }
        Ok(())
    }

    async fn book_stand_in(&self, ctx: &mut Context, a: Authorisation) -> Result<bool, Fault> {
        let row = self.card_now(ctx, &a.card_id).await?;
        let holder = PartyId::parse(&row.holder).map_err(|_| Fault::Damaged("holder"))?;
        let amount = amount_of(&row.currency, a.billing_minor)?;
        let key = hold_key(&a.id, true);
        // A hold of an earlier refusal goes first, so that no later release takes the new one.
        if a.void_unsent && !self.parts.money.void(&a.id).await {
            return Ok(false);
        }
        let cash = a.channel == "cash_machine";
        let payment = Payment {
            key: key.clone(),
            card: row.card_id()?,
            holder,
            funding: row.funding_ref.clone(),
            amount,
            cash,
            statement: String::new(),
        };
        let (movement, shortfall) = match self.parts.money.pay(&payment).await {
            Reserved::Held(movement) => (movement, None),
            Reserved::Unconfirmed => return Ok(false),
            // It is owed: it is booked, and what is missing is a debt.
            Reserved::Refused(_) => {
                let booking = Booking {
                    key: key.clone(),
                    kind: BookKind::Clearing,
                    card: payment.card,
                    holder,
                    funding: payment.funding.clone(),
                    amount,
                    cash,
                    movement: None,
                    hold: None,
                };
                match self.parts.money.book(&booking).await {
                    Booked::Done {
                        movement,
                        shortfall,
                    } if (0..=a.billing_minor).contains(&shortfall) => (movement, Some(shortfall)),
                    _ => return Ok(false),
                }
            }
        };
        let settings = self.settings();
        let until = a.decided_ms;
        let until = until.saturating_add(hold_lifetime(&settings, &a.category));
        let (module, value) = (self.clone(), Value::String(movement));
        transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let (module, a, value, key) = (module.clone(), a.clone(), value.clone(), key.clone());
            Box::pin(async move {
                let (row, mut now) = locked(tx, &a.connector, &a.processor_ref).await?;
                if now.state != "deciding" || !now.stand_in {
                    return Ok(true);
                }
                now.movement_id = value.as_str().map(str::to_owned);
                now.void_unsent = false;
                now.hold_expires_ms = Some(until);
                if let Some(minor) = shortfall {
                    "cleared".clone_into(&mut now.state);
                    now.prebooked_minor = now.billing_minor;
                    now.cleared_minor = now.billing_minor;
                    module.owe(tx, &row, Some(&now.id), &key, minor).await?;
                } else {
                    "held".clone_into(&mut now.state);
                }
                store(tx, &now).await?;
                Ok(true)
            })
        })
        .await
    }
}
