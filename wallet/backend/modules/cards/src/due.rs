// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What happens without a request: orders and reports that are still open, lifetimes,
//! expiry and renewal. Every step may run again.

use kit_db::Context;
use kit_ids::CardId;
use serde_json::json;

use crate::authorise::Authorisation;
use crate::module::{CardModule, transaction};
use crate::queries::{AnySuccessor, DueCards, DueHolds, OpenAuthorisations, UnsentReversals};
use crate::replace::store_successor;
use crate::request::end;
use crate::reversal::{amount_of, expire, overdue, reversal_sent, voided};
use crate::standin::hold_key;
use crate::store::{Fault, Row, lock, moment, save, tell};
use crate::{CardError, CardEvent};

fn millis(time: core::time::Duration) -> i64 {
    i64::try_from(time.as_millis()).unwrap_or(i64::MAX)
}

impl CardModule {
    /// Does what is due. To be called again and again; a step that fails stays due.
    ///
    /// # Errors
    /// That the database did not answer.
    pub async fn run_due(&self, ctx: &mut Context) -> Result<(), CardError> {
        // A fault leaves its work due for the next call.
        let _ = self.send_online(ctx).await;
        let _ = self.work_disputes(ctx).await;
        let _ = self.settle_topups(ctx).await;
        let _ = self.work_cash(ctx).await;
        let _ = self.book_stand_ins(ctx).await;
        let _ = self.book_clearings(ctx).await;
        let _ = self.compare_foreign(ctx).await;
        let _ = self.recover_debts(ctx).await;
        let _ = self.expire_holds(ctx).await;
        let _ = self.void_open(ctx).await;
        let _ = self.release_reversed(ctx).await;
        let mut after = String::new();
        loop {
            let Ok(ids) = self.due(ctx, &after).await else {
                return Err(CardError::ProcessorUnavailable);
            };
            let Some(last) = ids.last() else {
                // After the cards, so that a card that has just ended loses its tokens.
                let _ = self.sweep_tokens(ctx).await;
                return Ok(());
            };
            after.clone_from(last);
            for id in ids {
                let _ = self.one_due(ctx, &id).await;
            }
        }
    }

    async fn due(&self, ctx: &mut Context, after: &str) -> Result<Vec<String>, Fault> {
        let lead = millis(self.settings().renewal_lead);
        let horizon = moment(self.now_ms().saturating_add(lead))?;
        let month = horizon.get(..7).unwrap_or_default().to_owned();
        let after = after.to_owned();
        transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let (month, after) = (month.clone(), after.clone());
            Box::pin(async move {
                let found = tx.all::<DueCards>((&month, &after)).await?;
                Ok(found.into_iter().map(|f| f.0).collect())
            })
        })
        .await
    }

    async fn one_due(&self, ctx: &mut Context, id: &str) -> Result<(), Fault> {
        let renewal = self.age(ctx, id).await?;
        self.after_end(ctx, id).await?;
        self.advance(ctx, id).await?;
        self.push_controls(ctx, id).await?;
        if let Some(new) = renewal {
            self.advance(ctx, &new).await?;
        }
        Ok(())
    }

    /// Applies what time has done to one card; gives the ID of a new renewal card.
    async fn age(&self, ctx: &mut Context, id: &str) -> Result<Option<String>, Fault> {
        let (module, id) = (self.clone(), id.to_owned());
        let new_id = CardId::new(&*self.parts.clock, &*self.parts.random).to_string();
        transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let (module, id, new_id) = (module.clone(), id.clone(), new_id.clone());
            Box::pin(async move {
                let now = module.now_ms();
                let settings = module.settings();
                let mut row = lock(tx, &id).await?;
                let age = now.saturating_sub(row.created_ms);
                let sent = row.sent_ms.map(|at| now.saturating_sub(at));
                let month = moment(now)?.get(..7).unwrap_or_default().to_owned();
                let ended = row.expiry_month.as_ref().is_some_and(|m| *m < month);
                let working = ["active", "frozen", "blocked"].contains(&row.state.as_str());
                if row.state == "requested" && age >= millis(settings.request_lifetime) {
                    end(tx, &mut row, "cancelled", "not_paid", now).await?;
                } else if row.state == "sent" {
                    let since = sent.unwrap_or(0);
                    if since >= millis(settings.activation_lifetime) {
                        end(tx, &mut row, "cancelled", "not_activated", now).await?;
                    } else if since >= millis(settings.activation_reminder) && !row.reminded {
                        let last = row.sent_ms.unwrap_or(now);
                        let last =
                            moment(last.saturating_add(millis(settings.activation_lifetime)))?;
                        let last = last.get(..10).unwrap_or_default();
                        row.reminded = true;
                        row = save(tx, &row).await?;
                        let data = json!({ "cardId": row.id, "lastDate": last });
                        tell(tx, &row.id, CardEvent::ActivationDue, data).await?;
                    }
                } else if working && ended {
                    end(tx, &mut row, "expired", "expired", now).await?;
                } else if module.unused_single_use(tx, &row, age).await? {
                    end(tx, &mut row, "expired", "unused", now).await?;
                } else if module.renews(&row, now)? {
                    return module.renew(tx, &row, new_id).await;
                }
                Ok(None)
            })
        })
        .await
    }

    async fn unused_single_use(
        &self,
        tx: &mut kit_db::Tx<'_>,
        row: &Row,
        age: i64,
    ) -> Result<bool, Fault> {
        let old = age >= millis(self.settings().single_use_lifetime);
        if row.state != "active" || row.form != "single_use" || !old {
            return Ok(false);
        }
        let used = tx.optional::<crate::queries::UsedOnce>((&row.id,)).await?;
        Ok(used.is_some_and(|count| count.0 == 0))
    }

    fn renews(&self, row: &Row, now: i64) -> Result<bool, Fault> {
        let lead = millis(self.settings().renewal_lead);
        let horizon = moment(now.saturating_add(lead))?;
        let horizon = horizon.get(..7).unwrap_or_default();
        let due = row.expiry_month.as_deref().is_some_and(|m| m < horizon);
        let products = self.parts.products.all();
        let product = products.iter().find(|p| p.code == row.product_code);
        Ok(row.state == "active"
            && row.form != "single_use"
            && due
            && product.is_some_and(|p| p.renews))
    }

    async fn renew(
        &self,
        tx: &mut kit_db::Tx<'_>,
        row: &Row,
        new_id: String,
    ) -> Result<Option<String>, Fault> {
        // A renewal that was cancelled is not asked for again.
        if tx.optional::<AnySuccessor>((&row.id,)).await?.is_some() {
            return Ok(None);
        }
        let new = store_successor(tx, row, self.successor(row, new_id)).await?;
        let data = json!({ "cardId": row.id, "month": row.expiry_month });
        tell(tx, &row.id, CardEvent::Expiring, data).await?;
        Ok(Some(new.id))
    }

    /// Ends the holds whose lifetime has passed and releases their money (`CRD-046`).
    async fn expire_holds(&self, ctx: &mut Context) -> Result<(), Fault> {
        let now = self.now_ms();
        let found = transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            Box::pin(async move { Ok(tx.all::<DueHolds>((now,)).await?) })
        })
        .await?;
        for (text,) in found {
            let a = Authorisation::read(&text)?;
            transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
                let a = a.clone();
                Box::pin(async move { expire(tx, &a.connector, &a.processor_ref, now).await })
            })
            .await?;
        }
        Ok(())
    }

    /// Releases holds of authorisations that were not approved, until `movement` confirms.
    pub(crate) async fn void_open(&self, ctx: &mut Context) -> Result<(), Fault> {
        let start = "00000000-0000-0000-0000-000000000000".to_owned();
        let found = transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let start = start.clone();
            Box::pin(async move { Ok(tx.all::<OpenAuthorisations>((&start,)).await?) })
        })
        .await?;
        for (text,) in found {
            let a = Authorisation::read(&text)?;
            if a.state == "deciding" {
                transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
                    let a = a.clone();
                    Box::pin(
                        async move { overdue(tx, &a.id, &a.connector, &a.processor_ref).await },
                    )
                })
                .await?;
            } else if self.parts.money.void(&hold_key(&a.id, a.stand_in)).await
                // A report of the processor may stand on a refusal whose hold is still due.
                && (!a.stand_in || self.parts.money.void(&a.id).await)
            {
                transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
                    let a = a.clone();
                    Box::pin(async move { voided(tx, a).await })
                })
                .await?;
            }
        }
        Ok(())
    }

    /// Tells `movement` of reversed parts until it confirms.
    pub(crate) async fn release_reversed(&self, ctx: &mut Context) -> Result<(), Fault> {
        let found = transaction(&self.boundaries, ctx, "card.Sweep", |tx| {
            Box::pin(async move { Ok(tx.all::<UnsentReversals>(()).await?) })
        })
        .await?;
        for (processor, reference, movement, minor, currency) in found {
            let amount = amount_of(&currency, minor)?;
            let key = format!("{processor}:{reference}");
            let Some(movement) = movement else { continue };
            if self.parts.money.release(&movement, amount, &key).await {
                transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
                    let (processor, reference) = (processor.clone(), reference.clone());
                    Box::pin(async move { reversal_sent(tx, &processor, &reference).await })
                })
                .await?;
            }
        }
        Ok(())
    }
}
