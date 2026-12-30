// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What is owed on a card (`CRD-047`, `CRD-048`): booked when money is missing, recovered
//! from money that arrives, oldest first.

use kit_db::{Context, Tx};
use kit_ids::{CardId, HoldId, PartyId};
use serde_json::json;

use crate::module::{CardModule, transaction};
use crate::ports::{BookKind, Booked, Booking};
use crate::queries::{AttemptTaken, InDebt, InsertDebt, OldestDebts, OpenAttempt, ReadAttempt};
use crate::reversal::{amount_of, uuid};
use crate::store::{Fault, Row, lock, refused, tell};
use crate::{CardError, CardEvent};

/// Whether this person owes anything on a card.
pub(crate) async fn in_debt(tx: &mut Tx<'_>, holder: &str) -> Result<bool, Fault> {
    let found = tx.optional::<InDebt>((holder,)).await?;
    Ok(found.is_none_or(|count| count.0 > 0))
}

/// No new card and nothing wider while a debt is open (`WLT-1919`).
pub(crate) async fn refuse_in_debt(tx: &mut Tx<'_>, holder: &str) -> Result<(), Fault> {
    if in_debt(tx, holder).await? {
        return Err(refused(CardError::CardDebt));
    }
    Ok(())
}

impl CardModule {
    /// Books the missing part of one booking as a debt, once for its key.
    pub(crate) async fn owe(
        &self,
        tx: &mut Tx<'_>,
        row: &Row,
        authorisation: Option<&str>,
        source: &str,
        minor: i64,
    ) -> Result<(), Fault> {
        if minor <= 0 {
            return Ok(());
        }
        let id = uuid(HoldId::new(&*self.parts.clock, &*self.parts.random).to_bytes());
        let params = (
            &*id,
            &*row.id,
            &*row.holder,
            authorisation,
            source,
            &*row.funding_ref,
            &*row.currency,
            minor,
            self.now_ms(),
        );
        if tx.run::<InsertDebt>(params).await? == 0 {
            return Ok(());
        }
        let amount = json!({ "currencyCode": row.currency, "minorUnits": minor.to_string() });
        let data = json!({ "cardId": row.id, "amount": amount });
        tell(tx, &row.id, CardEvent::DebtBooked, data).await
    }

    /// Asks `movement` for what the oldest open debt of each wallet still owes (`CRD-048`).
    pub(crate) async fn recover_debts(&self, ctx: &mut Context) -> Result<(), Fault> {
        let found = transaction(&self.boundaries, ctx, "card.Sweep", |tx| {
            Box::pin(async move { Ok(tx.all::<OldestDebts>(()).await?) })
        })
        .await?;
        for (debt, card, holder, funding, currency) in found {
            let (id, of) = (debt.clone(), card.clone());
            let attempt = transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
                let (id, of) = (id.clone(), of.clone());
                Box::pin(async move {
                    lock(tx, &of).await?;
                    tx.run::<OpenAttempt>((&id,)).await?;
                    Ok(tx.optional::<ReadAttempt>((&id,)).await?)
                })
            })
            .await?;
            let Some((seq, asked)) = attempt else {
                continue;
            };
            let booking = Booking {
                key: format!("{debt}:{seq}"),
                kind: BookKind::DebtRecovery,
                card: CardId::parse(&card).map_err(|_| Fault::Damaged("card"))?,
                holder: PartyId::parse(&holder).map_err(|_| Fault::Damaged("holder"))?,
                funding,
                amount: amount_of(&currency, asked)?,
                cash: false,
                movement: None,
                hold: None,
            };
            let Booked::Done { shortfall, .. } = self.parts.money.book(&booking).await else {
                continue;
            };
            if !(0..=asked).contains(&shortfall) {
                self.parts.alerts.raise("card.bookingAnswer", &card);
                continue;
            }
            let taken = asked.saturating_sub(shortfall);
            let seq = i32::try_from(seq).map_err(|_| Fault::Damaged("attempt"))?;
            transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
                let (debt, card) = (debt.clone(), card.clone());
                Box::pin(async move {
                    lock(tx, &card).await?;
                    tx.run::<AttemptTaken>((&debt, seq, taken)).await?;
                    Ok(())
                })
            })
            .await?;
        }
        Ok(())
    }
}
