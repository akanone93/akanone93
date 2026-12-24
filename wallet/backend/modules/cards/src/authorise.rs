// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The decision on a payment of a prepaid card (`CRD-040` to `CRD-044`). Money is reserved by
//! `movement`; every doubt ends in no.

use core::time::Duration;

use kit_contract::{Admitted, Wire};
use kit_db::{Context, Deadline, Tx};
use kit_errors::GeneralError;
use kit_ids::{HoldId, PartyId};
use kit_money::Currency;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::controls::{settle, switched};
use crate::module::{CardModule, clean, connector, transaction};
use crate::ports::{NoMoney, Payment, Reserved};
use crate::queries::{
    DatabaseNow, FindAuthorisation, InsertAuthorisation, SaveAuthorisation, Spent, UsedOnce,
};
use crate::request::end;
use crate::reversal::uuid;
use crate::store::{
    Fault, Once, Row, by_reference, controls, lock, message, moment, not_found, tell,
};
use crate::{CardEvent, HandleAuthorisationRequest, HandleAuthorisationResponse, op};

/// How often a repeat looks for the decision of the first call.
const WAIT: Duration = Duration::from_millis(20);

/// The row of an authorisation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Authorisation {
    pub(crate) id: String,
    pub(crate) card_id: String,
    pub(crate) connector: String,
    pub(crate) processor_ref: String,
    pub(crate) channel: String,
    pub(crate) category: String,
    pub(crate) country: String,
    pub(crate) amount_minor: i64,
    pub(crate) amount_currency: String,
    pub(crate) billing_minor: i64,
    pub(crate) currency: String,
    pub(crate) reversed_minor: i64,
    pub(crate) state: String,
    pub(crate) reason: Option<String>,
    pub(crate) movement_id: Option<String>,
    pub(crate) single_use: bool,
    pub(crate) day: String,
    pub(crate) month: String,
    pub(crate) deadline_ms: i64,
    pub(crate) decided_ms: i64,
    pub(crate) void_unsent: bool,
    pub(crate) told: bool,
}

impl Authorisation {
    pub(crate) fn read(text: &str) -> Result<Self, Fault> {
        serde_json::from_str(text).map_err(|_| Fault::Damaged("authorisation"))
    }

    fn money(&self, minor: i64) -> Result<Value, Fault> {
        let currency = Currency::parse(&self.currency).map_err(|_| Fault::Damaged("currency"))?;
        Ok(json!({ "currencyCode": currency.code(), "minorUnits": minor.to_string() }))
    }

    /// The answer to the processor. Only an authorisation without a reason was approved.
    fn answer(&self) -> Result<HandleAuthorisationResponse, Fault> {
        message(match &self.reason {
            None if self.state != "deciding" => json!({
                "decision": "CARD_DECISION_APPROVE",
                "approvedAmount": self.money(self.billing_minor)?,
            }),
            reason => json!({
                "decision": "CARD_DECISION_DECLINE",
                "reason": reason.as_deref().unwrap_or("system"),
            }),
        })
    }
}

/// One call of the processor.
#[derive(Clone)]
struct Asked {
    once: Once,
    processor: String,
    request: HandleAuthorisationRequest,
    hashed: String,
}

/// What the first transaction has found.
enum Begun {
    Over(Box<HandleAuthorisationResponse>),
    /// Another call is deciding this authorisation.
    Wait,
    Pay(Box<Authorisation>, Box<Payment>),
}

/// The hash input of a request: all but the statement, which a processor signs anew.
fn content(mut written: Value) -> String {
    if let Value::Object(fields) = &mut written {
        fields.remove("statement");
    }
    written.to_string()
}

pub(crate) async fn database_now(tx: &mut Tx<'_>) -> Result<i64, Fault> {
    let found = tx.optional::<DatabaseNow>(()).await?;
    Ok(found.ok_or(Fault::Damaged("now"))?.0)
}

pub(crate) async fn store(tx: &mut Tx<'_>, authorisation: &Authorisation) -> Result<(), Fault> {
    let text = serde_json::to_string(authorisation);
    let text = text.map_err(|_| Fault::Damaged("authorisation"))?;
    tx.run::<SaveAuthorisation>((&authorisation.id, &text))
        .await?;
    Ok(())
}

/// Says that a payment was refused, with the reason (`CRD-043`).
pub(crate) async fn tell_refused(tx: &mut Tx<'_>, a: &Authorisation) -> Result<(), Fault> {
    let amount = a.money(a.billing_minor)?;
    let reason = a.reason.as_deref().unwrap_or("system");
    let data = json!({ "cardId": a.card_id, "amount": amount, "reasonCode": reason });
    tell(tx, &a.card_id, CardEvent::PaymentRefused, data).await
}

/// Ends an undecided authorisation with no. What may be held is to be released.
pub(crate) async fn give_up(
    tx: &mut Tx<'_>,
    a: &mut Authorisation,
    reason: &str,
) -> Result<(), Fault> {
    "refused".clone_into(&mut a.state);
    a.reason = Some(reason.to_owned());
    a.void_unsent = true;
    store(tx, a).await?;
    tell_refused(tx, a).await
}

/// A single-use card is over when its payment is (`CRD-017`).
pub(crate) async fn spend_single_use(tx: &mut Tx<'_>, card: &str, now: i64) -> Result<(), Fault> {
    let mut row = lock(tx, card).await?;
    if row.form == "single_use" && ["active", "frozen", "blocked"].contains(&row.state.as_str()) {
        end(tx, &mut row, "cancelled", "used", now).await?;
    }
    Ok(())
}

impl CardModule {
    pub(crate) async fn authorise(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::HandleAuthorisation>,
        request: HandleAuthorisationRequest,
    ) -> Result<HandleAuthorisationResponse, Fault> {
        let hashed = content(clean(&request)?);
        let limit = Deadline::after(self.settings().authorisation_deadline);
        if request.stand_in {
            // Booking what the processor decided alone is a later step; it stays unanswered.
            return Err(GeneralError::FeatureDisabled.into());
        }
        let asked = Asked {
            once: Once::of(admitted, &Value::String(hashed.clone()))?,
            processor: connector(admitted),
            request,
            hashed,
        };
        loop {
            let (module, asked_now) = (self.clone(), asked.clone());
            let begun = transaction(ctx, "card.HandleAuthorisation", move |tx| {
                let (module, asked) = (module.clone(), asked_now.clone());
                Box::pin(async move { module.begin(tx, &asked).await })
            })
            .await?;
            match begun {
                Begun::Over(answer) => return Ok(*answer),
                Begun::Wait => {
                    let waited = limit.limit(tokio::time::sleep(WAIT)).await;
                    waited.map_err(|_| GeneralError::DeadlineExceeded)?;
                }
                Begun::Pay(mine, payment) => {
                    return self.decide(ctx, asked, &mine, &payment, limit).await;
                }
            }
        }
    }

    /// Reserves the money and writes the decision. A no may come late; a yes that is not
    /// written in time is taken back and never sent (`CRD-042`).
    async fn decide(
        &self,
        ctx: &mut Context,
        asked: Asked,
        mine: &Authorisation,
        payment: &Payment,
        limit: Deadline,
    ) -> Result<HandleAuthorisationResponse, Fault> {
        let paid = limit.limit(self.parts.money.pay(payment)).await;
        let paid = paid.unwrap_or(Reserved::Unconfirmed);
        let held = matches!(paid, Reserved::Held(_));
        let conclude = self.conclude(ctx, asked, paid);
        let concluded = if held {
            limit.limit(conclude).await.ok()
        } else {
            Some(conclude.await)
        };
        let answer = concluded.transpose()?;
        if answer.is_none() {
            self.revoke(ctx, mine).await?;
        }
        if answer.as_ref().is_none_or(|a| a.approved_amount.is_none()) {
            // What is not released in time stays due for the next run.
            let _ = limit.limit(self.parts.money.void(&mine.id)).await;
        }
        answer.ok_or_else(|| GeneralError::DeadlineExceeded.into())
    }

    /// Repeat, card state, controls and card limits, in this order, under the lock of the card.
    async fn begin(&self, tx: &mut Tx<'_>, asked: &Asked) -> Result<Begun, Fault> {
        let Asked {
            once,
            processor,
            request,
            hashed,
        } = asked;
        let stored = once.answered::<HandleAuthorisationResponse>(tx).await?;
        let id = by_reference(tx, processor, request.card_ref.as_str()).await?;
        let row = lock(tx, &id).await?;
        let reference = request.authorisation_ref.as_str();
        let found = tx
            .optional::<FindAuthorisation>((processor, reference, hashed))
            .await?;
        // A repeat is answered from the authorisation as it now is: a late approval that was
        // taken back is never given out from the stored answer.
        if let Some((text, same)) = found {
            return self
                .repeated(tx, once, Authorisation::read(&text)?, same)
                .await;
        }
        if let Some(first) = stored {
            return Ok(Begun::Over(Box::new(first)));
        }
        let mut authorisation = self.new_authorisation(tx, &row, asked).await?;
        authorisation.reason = self.refusal(tx, &row, &authorisation, request).await?;
        if authorisation.reason.is_some() {
            "refused".clone_into(&mut authorisation.state);
        }
        let text = serde_json::to_string(&authorisation);
        let text = text.map_err(|_| Fault::Damaged("authorisation"))?;
        tx.run::<InsertAuthorisation>((&text, hashed)).await?;
        if authorisation.reason.is_some() {
            tell_refused(tx, &authorisation).await?;
            let answer = once.answer(tx, authorisation.answer()?).await?;
            return Ok(Begun::Over(Box::new(answer)));
        }
        let payment = Payment {
            key: authorisation.id.clone(),
            card: row.card_id()?,
            holder: PartyId::parse(&row.holder).map_err(|_| Fault::Damaged("holder"))?,
            funding: row.funding_ref.clone(),
            amount: request.billing_amount,
            cash: is_cash(request),
            statement: request.statement.as_str().to_owned(),
        };
        Ok(Begun::Pay(Box::new(authorisation), Box::new(payment)))
    }

    async fn new_authorisation(
        &self,
        tx: &mut Tx<'_>,
        row: &Row,
        asked: &Asked,
    ) -> Result<Authorisation, Fault> {
        let request = &asked.request;
        let new_id = HoldId::new(&*self.parts.clock, &*self.parts.random);
        let now = self.now_ms();
        let today = moment(now)?;
        let millis = self.settings().authorisation_deadline.as_millis();
        let until = database_now(tx)
            .await?
            .saturating_add(i64::try_from(millis).unwrap_or(0));
        Ok(Authorisation {
            id: uuid(new_id.to_bytes()),
            card_id: row.id.clone(),
            connector: asked.processor.clone(),
            processor_ref: request.authorisation_ref.as_str().to_owned(),
            channel: request.channel.code().to_owned(),
            category: request.merchant.category.as_str().to_owned(),
            country: request.merchant.country.as_str().to_owned(),
            amount_minor: request.amount.minor_units(),
            amount_currency: request.amount.currency().code().to_owned(),
            billing_minor: request.billing_amount.minor_units().max(0),
            // The currency that was sent: a held one is always that of the card.
            currency: request.billing_amount.currency().code().to_owned(),
            reversed_minor: 0,
            state: "deciding".to_owned(),
            reason: None,
            movement_id: None,
            single_use: row.form == "single_use",
            day: today.get(..10).unwrap_or_default().to_owned(),
            month: today.get(..7).unwrap_or_default().to_owned(),
            deadline_ms: until,
            decided_ms: now,
            void_unsent: false,
            told: false,
        })
    }

    /// The same reference again: the same answer, or for other content a no and an alert.
    async fn repeated(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        mut first: Authorisation,
        same: bool,
    ) -> Result<Begun, Fault> {
        if !same {
            self.parts
                .alerts
                .raise("card.authorisationChanged", &first.card_id);
            let no = json!({ "decision": "CARD_DECISION_DECLINE", "reason": "system" });
            let answer = once.answer(tx, message(no)?).await?;
            return Ok(Begun::Over(Box::new(answer)));
        }
        if first.state == "deciding" {
            if database_now(tx).await? <= first.deadline_ms {
                return Ok(Begun::Wait);
            }
            give_up(tx, &mut first, "system").await?;
        }
        if first.state == "held" && first.reason.is_none() && !first.told {
            first.told = true;
            store(tx, &first).await?;
        }
        let answer = first.answer()?;
        once.keep(tx, Some(&answer.write().to_string())).await?;
        Ok(Begun::Over(Box::new(answer)))
    }

    /// The reason of §15 for a no, if the card or its controls give one.
    async fn refusal(
        &self,
        tx: &mut Tx<'_>,
        row: &Row,
        a: &Authorisation,
        request: &HandleAuthorisationRequest,
    ) -> Result<Option<String>, Fault> {
        let no = |reason: &str| Ok(Some(reason.to_owned()));
        if row.state != "active" {
            return no("card_state");
        }
        let billing = request.billing_amount;
        let asks_money = ["payment", "cash"].contains(&request.kind.code());
        if row.kind != "wallet"
            || !asks_money
            || billing.minor_units() <= 0
            || billing.currency().code() != row.currency
        {
            return no("system");
        }
        let mut control = controls(tx, &row.id).await?;
        settle(&mut control, self.now_ms());
        if is_cash(request) && !switched(&control, 3) {
            return no("cash_machine");
        }
        let used = match a.channel.as_str() {
            "online" => Some((0, "online")),
            "contactless" => Some((2, "contactless")),
            "stripe" => Some((4, "magnetic_stripe")),
            _ => None,
        };
        if let Some((_, reason)) = used.filter(|(place, _)| !switched(&control, *place)) {
            return no(reason);
        }
        if a.country != self.settings().home_country && !switched(&control, 1) {
            return no("abroad");
        }
        if control.blocked.contains(&a.category) {
            return no("category");
        }
        if control
            .merchants
            .iter()
            .any(|m| m == request.merchant.merchant_ref.as_str())
        {
            return no("merchant_blocked");
        }
        if !control.regions.is_empty() && !control.regions.contains(&a.country) {
            return no("region");
        }
        self.over_limit(tx, row, a, &control.limits, request).await
    }

    async fn over_limit(
        &self,
        tx: &mut Tx<'_>,
        row: &Row,
        a: &Authorisation,
        own: &[Option<i64>; 3],
        request: &HandleAuthorisationRequest,
    ) -> Result<Option<String>, Fault> {
        // An authorisation that raises an earlier one counts with it for one payment.
        let mut payment = a.billing_minor;
        if let Some(earlier) = &request.increases_ref {
            let found = tx
                .optional::<FindAuthorisation>((&a.connector, earlier.as_str(), ""))
                .await?;
            let earlier = found.map(|f| Authorisation::read(&f.0)).transpose()?;
            let Some(earlier) = earlier.filter(|e| e.card_id == a.card_id && e.state == "held")
            else {
                return Ok(Some("system".to_owned()));
            };
            payment = payment.saturating_add(earlier.billing_minor);
        }
        let spent = tx.optional::<Spent>((&row.id, &a.month, &a.day)).await?;
        let (day, month, _) = spent.ok_or(Fault::Damaged("spent"))?;
        if a.single_use {
            let used = tx.optional::<UsedOnce>((&row.id,)).await?;
            if used.is_none_or(|count| count.0 > 0) {
                return Ok(Some("card_state".to_owned()));
            }
        }
        let most = self.maximum_of(row);
        let wanted = [
            ("limit_payment", payment),
            ("limit_day", day.saturating_add(a.billing_minor)),
            ("limit_month", month.saturating_add(a.billing_minor)),
        ];
        let passed = wanted
            .iter()
            .zip(own.iter().zip(most))
            .find(|((_, sum), (own, most))| {
                [**own, *most].iter().flatten().any(|limit| sum > limit)
            });
        Ok(passed.map(|((reason, _), _)| (*reason).to_owned()))
    }

    /// Writes the decision, if the card still works and the time has not passed.
    async fn conclude(
        &self,
        ctx: &mut Context,
        asked: Asked,
        paid: Reserved,
    ) -> Result<HandleAuthorisationResponse, Fault> {
        transaction(ctx, "card.HandleAuthorisation", move |tx| {
            let (asked, paid) = (asked.clone(), paid.clone());
            Box::pin(async move { conclude_locked(tx, &asked, paid).await })
        })
        .await
    }
}

async fn conclude_locked(
    tx: &mut Tx<'_>,
    asked: &Asked,
    paid: Reserved,
) -> Result<HandleAuthorisationResponse, Fault> {
    let reference = asked.request.authorisation_ref.as_str();
    let (card, mut a) = locked(tx, &asked.processor, reference).await?;
    if a.state == "deciding" {
        let late = database_now(tx).await? >= a.deadline_ms;
        match paid {
            Reserved::Held(movement) if card.state == "active" && !late => {
                "held".clone_into(&mut a.state);
                a.movement_id = Some(movement);
                store(tx, &a).await?;
            }
            Reserved::Refused(why) => {
                let why = match why {
                    NoMoney::Funds => "funds",
                    NoMoney::BankLimit => "bank_limit",
                    NoMoney::Risk => "risk",
                    NoMoney::System => "system",
                };
                give_up(tx, &mut a, why).await?;
            }
            _ if card.state != "active" => give_up(tx, &mut a, "card_state").await?,
            _ => give_up(tx, &mut a, "system").await?,
        }
    }
    let answer = a.answer()?;
    asked
        .once
        .keep(tx, Some(&answer.write().to_string()))
        .await?;
    Ok(answer)
}

/// The authorisation under the lock of its card, which is taken first.
pub(crate) async fn locked(
    tx: &mut Tx<'_>,
    processor: &str,
    reference: &str,
) -> Result<(Row, Authorisation), Fault> {
    let found = tx
        .optional::<FindAuthorisation>((processor, reference, ""))
        .await?;
    let card = Authorisation::read(&found.ok_or_else(not_found)?.0)?.card_id;
    let card = lock(tx, &card).await?;
    let found = tx
        .optional::<FindAuthorisation>((processor, reference, ""))
        .await?;
    Ok((card, Authorisation::read(&found.ok_or_else(not_found)?.0)?))
}

fn is_cash(request: &HandleAuthorisationRequest) -> bool {
    request.channel.code() == "cash_machine" || request.kind.code() == "cash"
}
