// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The decision on a payment of a prepaid card (`CRD-040` to `CRD-044`). Money is reserved by
//! `movement`; every doubt ends in no.

use core::time::Duration;

use kit_contract::Admitted;
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_ids::{HoldId, PartyId};
use kit_money::{Currency, Money};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::controls::{settle, switched};
use crate::module::{CardModule, clean, connector, transaction};
use crate::ports::{NoMoney, Payment, Reserved};
use crate::queries::{
    DatabaseNow, FindAuthorisation, InsertAuthorisation, InsertReversal, ReversalSent,
    SaveAuthorisation, Spent, UsedOnce,
};
use crate::request::end;
use crate::store::{
    Fault, Once, Row, by_reference, controls, lock, message, moment, not_found, tell,
};
use crate::{
    CardEvent, HandleAuthorisationRequest, HandleAuthorisationResponse, HandleReversalRequest,
    HandleReversalResponse, op,
};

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

async fn database_now(tx: &mut Tx<'_>) -> Result<i64, Fault> {
    let found = tx.optional::<DatabaseNow>(()).await?;
    Ok(found.ok_or(Fault::Damaged("now"))?.0)
}

async fn store(tx: &mut Tx<'_>, authorisation: &Authorisation) -> Result<(), Fault> {
    let text = serde_json::to_string(authorisation);
    let text = text.map_err(|_| Fault::Damaged("authorisation"))?;
    tx.run::<SaveAuthorisation>((&authorisation.id, &text)).await?;
    Ok(())
}

/// Says that a payment was refused, with the reason (`CRD-043`).
async fn tell_refused(tx: &mut Tx<'_>, a: &Authorisation) -> Result<(), Fault> {
    let amount = a.money(a.billing_minor)?;
    let reason = a.reason.as_deref().unwrap_or("system");
    let data = json!({ "cardId": a.card_id, "amount": amount, "reasonCode": reason });
    tell(tx, &a.card_id, CardEvent::PaymentRefused, data).await
}

/// Ends an undecided authorisation with no. What may be held is to be released.
async fn give_up(tx: &mut Tx<'_>, a: &mut Authorisation, reason: &str) -> Result<(), Fault> {
    "refused".clone_into(&mut a.state);
    a.reason = Some(reason.to_owned());
    a.void_unsent = true;
    store(tx, a).await?;
    tell_refused(tx, a).await
}

/// A single-use card is over when its payment is (`CRD-017`).
async fn spend_single_use(tx: &mut Tx<'_>, card: &str, now: i64) -> Result<(), Fault> {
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
        let started = tokio::time::Instant::now();
        let deadline = self.settings().authorisation_deadline;
        if request.stand_in {
            // Booking what the processor decided alone is a later step; it stays unanswered.
            return Err(GeneralError::FeatureDisabled.into());
        }
        let once = Once::of(admitted, &Value::String(hashed.clone()))?;
        let processor = connector(admitted);
        loop {
            let begun = {
                let (module, once) = (self.clone(), once.clone());
                let (processor, request, hashed) = (processor.clone(), request.clone(), hashed.clone());
                transaction(ctx, "card.HandleAuthorisation", move |tx| {
                    let (module, once) = (module.clone(), once.clone());
                    let (processor, request, hashed) = (processor.clone(), request.clone(), hashed.clone());
                    Box::pin(async move {
                        module.begin(tx, &once, &processor, &request, &hashed).await
                    })
                })
                .await?
            };
            match begun {
                Begun::Over(answer) => return Ok(*answer),
                Begun::Wait if started.elapsed() > deadline => {
                    return Err(GeneralError::DeadlineExceeded.into());
                }
                Begun::Wait => tokio::time::sleep(WAIT).await,
                Begun::Pay(authorisation, payment) => {
                    let left = deadline.saturating_sub(started.elapsed());
                    let paid = tokio::time::timeout(left, self.parts.money.pay(&payment)).await;
                    let paid = paid.unwrap_or(Reserved::Unconfirmed);
                    let answer = self
                        .conclude(ctx, once, authorisation.processor_ref.clone(), processor, hashed, paid)
                        .await?;
                    self.void_open(ctx).await?;
                    // A late approval is not sent; the processor reverses what it got no
                    // answer for.
                    if started.elapsed() > deadline && answer.approved_amount.is_some() {
                        return Err(GeneralError::DeadlineExceeded.into());
                    }
                    return Ok(answer);
                }
            }
        }
    }

    /// Repeat, card state, controls and card limits, in this order, under the lock of the card.
    async fn begin(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        processor: &str,
        request: &HandleAuthorisationRequest,
        hashed: &str,
    ) -> Result<Begun, Fault> {
        if let Some(first) = once.answered(tx).await? {
            return Ok(Begun::Over(Box::new(first)));
        }
        let id = by_reference(tx, processor, request.card_ref.as_str()).await?;
        let row = lock(tx, &id).await?;
        let reference = request.authorisation_ref.as_str();
        let found = tx.optional::<FindAuthorisation>((processor, reference, hashed)).await?;
        if let Some((text, same)) = found {
            return self.repeated(tx, once, Authorisation::read(&text)?, same).await;
        }
        let new_id = HoldId::new(&*self.parts.clock, &*self.parts.random);
        let now = self.now_ms();
        let today = moment(now)?;
        let millis = self.settings().authorisation_deadline.as_millis();
        let until = database_now(tx).await?.saturating_add(i64::try_from(millis).unwrap_or(0));
        let mut authorisation = Authorisation {
            id: uuid(new_id.to_bytes()),
            card_id: row.id.clone(),
            connector: processor.to_owned(),
            processor_ref: reference.to_owned(),
            channel: request.channel.code().to_owned(),
            category: request.merchant.category.as_str().to_owned(),
            country: request.merchant.country.as_str().to_owned(),
            amount_minor: request.amount.minor_units(),
            amount_currency: request.amount.currency().code().to_owned(),
            billing_minor: request.billing_amount.minor_units().max(0),
            currency: row.currency.clone(),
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
        };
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
            cash: request.channel.code() == "cash_machine" || request.kind.code() == "cash",
            statement: request.statement.as_str().to_owned(),
        };
        Ok(Begun::Pay(Box::new(authorisation), Box::new(payment)))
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
            self.parts.alerts.raise("card.authorisationChanged", &first.card_id);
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
        let answer = once.answer(tx, first.answer()?).await?;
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
        let used = match a.channel.as_str() {
            "online" => Some((0, "online")),
            "contactless" => Some((2, "contactless")),
            "cash_machine" => Some((3, "cash_machine")),
            "stripe" => Some((4, "magnetic_stripe")),
            _ => None,
        };
        if let Some((place, reason)) = used.filter(|(place, _)| !switched(&control, *place)) {
            return Ok(Some(reason.to_owned()).filter(|_| place < 5));
        }
        if a.country != self.settings().home_country && !switched(&control, 1) {
            return no("abroad");
        }
        if control.blocked.contains(&a.category) {
            return no("category");
        }
        if control.merchants.iter().any(|m| m == request.merchant.merchant_ref.as_str()) {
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
            let found = tx.optional::<FindAuthorisation>((&a.connector, earlier.as_str(), "")).await?;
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
        let passed = wanted.iter().zip(own.iter().zip(most)).find(|((_, sum), (own, most))| {
            [**own, *most].iter().flatten().any(|limit| sum > limit)
        });
        Ok(passed.map(|((reason, _), _)| (*reason).to_owned()))
    }

    /// Writes the decision, if the card still works and the time has not passed.
    async fn conclude(
        &self,
        ctx: &mut Context,
        once: Once,
        reference: String,
        processor: String,
        hashed: String,
        paid: Reserved,
    ) -> Result<HandleAuthorisationResponse, Fault> {
        transaction(ctx, "card.HandleAuthorisation", move |tx| {
            let (once, reference) = (once.clone(), reference.clone());
            let (processor, hashed, paid) = (processor.clone(), hashed.clone(), paid.clone());
            Box::pin(async move {
                if let Some(first) = once.answered(tx).await? {
                    return Ok(first);
                }
                let params = (&*processor, &*reference, &*hashed);
                let found = tx.optional::<FindAuthorisation>(params).await?;
                let mut a = Authorisation::read(&found.ok_or_else(not_found)?.0)?;
                // The card is locked before its authorisation is changed.
                let card = lock(tx, &a.card_id).await?;
                let found = tx.optional::<FindAuthorisation>(params).await?;
                a = Authorisation::read(&found.ok_or_else(not_found)?.0)?;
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
                once.answer(tx, a.answer()?).await
            })
        })
        .await
    }

    pub(crate) async fn reverse(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::HandleReversal>,
        request: HandleReversalRequest,
    ) -> Result<HandleReversalResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        let processor = connector(admitted);
        let now = self.now_ms();
        let answer = transaction(ctx, "card.HandleReversal", move |tx| {
            let (once, processor, request) = (once.clone(), processor.clone(), request.clone());
            Box::pin(async move {
                if let Some(first) = once.answered::<HandleReversalResponse>(tx).await? {
                    return Ok(first);
                }
                apply_reversal(tx, &processor, &request, now).await?;
                once.answer(tx, message(json!({ "accepted": true }))?).await
            })
        })
        .await?;
        self.release_reversed(ctx).await?;
        self.void_open(ctx).await?;
        Ok(answer)
    }
}

/// Releases a part of a hold, once for each reversal (`CRD-044`).
async fn apply_reversal(
    tx: &mut Tx<'_>,
    processor: &str,
    request: &HandleReversalRequest,
    now: i64,
) -> Result<(), Fault> {
    let reference = request.authorisation_ref.as_str();
    let found = tx.optional::<FindAuthorisation>((processor, reference, "")).await?;
    let card = Authorisation::read(&found.ok_or_else(not_found)?.0)?.card_id;
    lock(tx, &card).await?;
    let found = tx.optional::<FindAuthorisation>((processor, reference, "")).await?;
    let mut a = Authorisation::read(&found.ok_or_else(not_found)?.0)?;
    if a.state == "deciding" {
        give_up(tx, &mut a, "system").await?;
        return Ok(());
    }
    if a.state != "held" {
        return Ok(());
    }
    let amount = request.amount;
    let left = a.billing_minor.saturating_sub(a.reversed_minor);
    let part = if amount.currency().code() == a.currency && amount.minor_units() > 0 {
        amount.minor_units().min(left)
    } else if amount.currency().code() == a.amount_currency && amount.minor_units() == a.amount_minor {
        left
    } else {
        return Err(GeneralError::InvalidRequest { field: "amount" }.into());
    };
    let once = (processor, request.reversal_ref.as_str(), &*a.id, part, false);
    if tx.run::<InsertReversal>(once).await? == 0 {
        return Ok(());
    }
    a.reversed_minor = a.reversed_minor.saturating_add(part);
    if a.reversed_minor == a.billing_minor {
        "reversed".clone_into(&mut a.state);
    }
    store(tx, &a).await?;
    if a.state == "reversed" {
        spend_single_use(tx, &a.card_id, now).await?;
    }
    Ok(())
}

/// The text of a `UUID`.
pub(crate) fn uuid(bytes: [u8; 16]) -> String {
    let n = u128::from_be_bytes(bytes);
    let text = format!("{n:032x}");
    let part = |from: usize, to: usize| text.get(from..to).unwrap_or_default().to_owned();
    [part(0, 8), part(8, 12), part(12, 16), part(16, 20), part(20, 32)].join("-")
}

/// Keeps the types of the card of a payment in one place.
pub(crate) fn amount_of(currency: &str, minor: i64) -> Result<Money, Fault> {
    let currency = Currency::parse(currency).map_err(|_| Fault::Damaged("currency"))?;
    Ok(Money::new(currency, minor))
}

/// Saves a settled authorisation and marks a sent reversal.
pub(crate) async fn voided(tx: &mut Tx<'_>, mut a: Authorisation) -> Result<(), Fault> {
    a.void_unsent = false;
    store(tx, &a).await
}

pub(crate) async fn reversal_sent(tx: &mut Tx<'_>, processor: &str, reference: &str) -> Result<(), Fault> {
    tx.run::<ReversalSent>((processor, reference)).await?;
    Ok(())
}

/// Ends an authorisation that nobody has decided in time.
pub(crate) async fn overdue(tx: &mut Tx<'_>, id: &str, processor: &str, reference: &str) -> Result<(), Fault> {
    let found = tx.optional::<FindAuthorisation>((processor, reference, "")).await?;
    let card = Authorisation::read(&found.ok_or_else(not_found)?.0)?.card_id;
    lock(tx, &card).await?;
    let found = tx.optional::<FindAuthorisation>((processor, reference, "")).await?;
    let mut a = Authorisation::read(&found.ok_or_else(not_found)?.0)?;
    if a.id == id && a.state == "deciding" && database_now(tx).await? > a.deadline_ms {
        give_up(tx, &mut a, "system").await?;
    }
    Ok(())
}
