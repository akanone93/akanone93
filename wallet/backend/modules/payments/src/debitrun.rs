// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The debits of the networks: announced, decided on their day, told (PMT-080 to PMT-085).

use kit_contract::Wire;
use kit_db::{Cause, Context, Digest, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{BusinessDate, CalendarDate, MandateId, PartyId};
use kit_money::Money;
use serde_json::{Value, json};

use crate::debits::{field, of, parsed, sum};
use crate::fault::{Fault, invalid, not_found};
use crate::module::PaymentModule;
use crate::ports::{DebitNews, DebitOrder, DebitSent, Outside};
use crate::queries::{
    DebitByRef, DebitExecuted, DebitGivenBack, DebitNetworkBack, DebitReason, DebitRefused,
    DebitRow, DebitSend, DebitTold, DebitWork, InsertDebit, InsertPayee,
};
use crate::records::{code, row, uuid};
use crate::{
    PaymentDebitAnnounced, PaymentDebitExecuted, PaymentDebitRefused, PaymentError, PaymentEvent,
};

const ANNOUNCE: &str = "payment.AnnounceDebit";
const RUN: &str = "payment.RunDebits";

/// A debit as a network announces it.
pub struct DebitAnnouncement {
    /// The network's reference, unique.
    pub external_ref: String,
    /// The account that is charged.
    pub account: String,
    /// The network's ID of the payee.
    pub payee_id: String,
    /// The name of the payee.
    pub payee_name: String,
    /// The network's mandate reference.
    pub mandate_ref: String,
    /// What is charged.
    pub amount: Money,
    /// The day.
    pub day: CalendarDate,
    /// The largest amount of one debit that the payee asks for.
    pub most: i64,
    /// `day`, `week`, `month` or `year`.
    pub rhythm: String,
    /// The last day of the mandate that the payee asks for, where there is one.
    pub ends: Option<CalendarDate>,
}

/// The event of this state of a debit.
fn event(id: &str, debit: &Value, reason: Option<&str>) -> Result<PaymentEvent, Fault> {
    let damaged = || Fault::Damaged("debit");
    let debit_id = kit_contract::UuidText::parse(id).map_err(|_| damaged())?;
    let party_id = PartyId::parse(field(debit, "party")?).map_err(|_| damaged())?;
    let payee_name_hash = kit_contract::Hash::parse(field(debit, "nameHash")?);
    let payee_name_hash = payee_name_hash.map_err(|_| damaged())?;
    let amount = sum(debit, "amount")?;
    let day = BusinessDate::parse(field(debit, "day")?).map_err(|_| damaged())?;
    let mandate_id = MandateId::parse(field(debit, "mandate")?).ok();
    let reason = reason.map(code).transpose()?;
    macro_rules! of {
        ($kind:ident, $event:ident) => {
            PaymentEvent::$kind($event {
                debit_id,
                party_id,
                payee_name_hash,
                amount,
                day,
                mandate_id,
                reason,
            })
        };
    }
    Ok(match field(debit, "state")? {
        "executed" => of!(DebitExecuted, PaymentDebitExecuted),
        "refused" => of!(DebitRefused, PaymentDebitRefused),
        _ => of!(DebitAnnounced, PaymentDebitAnnounced),
    })
}

/// Writes the event of the debit as it now stands.
async fn publish(tx: &mut Tx<'_>, id: RowId) -> Result<(), Fault> {
    let found = tx.optional::<DebitRow>((id,)).await?;
    let debit = parsed(&found.ok_or(Fault::Damaged("debit"))?.0)?;
    let id = uuid(*id.as_bytes())?;
    let reason = of(&debit, "reason").as_str();
    kit_events::write(tx, id.as_str(), &event(id.as_str(), &debit, reason)?).await?;
    Ok(())
}

/// The code of the network for the reason of a refusal (PMT-081, PMT-085); a reason without
/// a code of its own goes as its word.
fn network_code(reason: &str) -> &str {
    match reason {
        "above" | "ended" | "no_mandate" | "number" | "rhythm" => "WLT-1121",
        "funds" => "WLT-1003",
        other => other,
    }
}

async fn refuse_row(tx: &mut Tx<'_>, id: RowId, reason: &str) -> Result<(), Fault> {
    if tx.run::<DebitRefused>((id, reason)).await? == 1 {
        publish(tx, id).await?;
    }
    Ok(())
}

impl<O: Outside> PaymentModule<O> {
    pub(crate) fn now(&self) -> i64 {
        self.clock.now().unix_millis()
    }

    pub(crate) async fn debit(&self, ctx: &mut Context, id: RowId) -> Result<Value, Fault> {
        let found = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<DebitRow>((id,))))
            .await?;
        parsed(&found.ok_or_else(not_found)?.0)
    }

    /// Stores what a network announced; `false` for a repeat of the same.
    ///
    /// # Errors
    /// Debits are off, the announcement is not sound, or its reference was used otherwise.
    pub async fn announce_debit(
        &self,
        ctx: &mut Context,
        said: &DebitAnnouncement,
    ) -> Result<bool, kit_contract::Refusal<PaymentError>> {
        Ok(self.announce(ctx, said).await?)
    }

    async fn announce(&self, ctx: &mut Context, said: &DebitAnnouncement) -> Result<bool, Fault> {
        let sound =
            |t: &str| (1..=64).contains(&t.len()) && t.chars().all(|c| c.is_ascii_graphic());
        if !self.outside.rules().debits_allowed {
            return Err(Fault::General(kit_errors::GeneralError::FeatureDisabled));
        }
        if !sound(&said.external_ref) || !sound(&said.mandate_ref) || !sound(&said.payee_id) {
            return Err(invalid("external_ref"));
        }
        if !crate::shop::honest(&said.payee_name) || said.amount.minor_units() <= 0 {
            return Err(invalid("payee_name"));
        }
        let all = json!([
            said.account,
            said.payee_id,
            said.payee_name,
            said.mandate_ref,
            said.amount.write(),
            said.day.to_string(),
            said.most,
            said.rhythm,
            said.ends.map(|d| d.to_string()),
        ]);
        let content = Digest::new(self.keys.hash("debit", &[all.to_string().as_bytes()]));
        let reference = said.external_ref.as_str();
        let held = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<DebitByRef>((reference,))))
            .await?;
        if let Some((_, stored)) = held {
            let same = stored == content;
            return same
                .then_some(false)
                .ok_or(Fault::General(kit_errors::GeneralError::KeyReused));
        }
        // A day that has passed would open the sums of an earlier day again.
        let today = self.clock.now().to_string();
        if said.day.to_string().as_str() < today.get(..10).ok_or(Fault::Damaged("time"))? {
            return Err(invalid("day"));
        }
        let party = self.outside.holder(&said.account).await;
        let party = party.ok().flatten().ok_or_else(not_found)?;
        let payee = Digest::new(self.keys.hash("payee", &[said.payee_id.as_bytes()]));
        // Spaces, points and case do not make another name (PMT-083).
        let letters = said.payee_name.chars().filter(|c| c.is_alphanumeric());
        let name: String = letters.flat_map(char::to_lowercase).collect();
        let name = Digest::new(self.keys.hash("payee-name", &[name.as_bytes()]));
        let key = self
            .keys
            .short("payee-note", &[party.as_bytes(), payee.as_bytes()]);
        let note = self.outside.put_note(&party, &said.payee_name, key).await;
        let note = note.map_err(|_| Fault::Damaged("note"))?;
        let hashes = [payee, name, content];
        self.store_debit(ctx, said, (party.as_str(), note.as_str()), hashes)
            .await?;
        Ok(true)
    }

    /// The payee where it is new, the debit and its event, together.
    async fn store_debit(
        &self,
        ctx: &mut Context,
        said: &DebitAnnouncement,
        (party, note): (&str, &str),
        [payee, name, content]: [Digest; 3],
    ) -> Result<(), Fault> {
        let reference = said.external_ref.as_str();
        let mandate = MandateId::new(&*self.clock, &*self.random).to_string();
        let id = row(uuid(self.keys.short("debit-id", &[reference.as_bytes()]))?.as_str())?;
        let mandate = mandate.as_str();
        let day = said.day.to_string();
        let day = day.as_str();
        let ends = said.ends.map(|d| d.to_string());
        let ends = ends.as_deref();
        self.boundaries
            .step_boundary(Boundary::new(ANNOUNCE, "store_debit", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(ANNOUNCE), |tx| {
            Box::pin(async move {
                let currency = said.amount.currency();
                let terms = (
                    party,
                    payee,
                    name,
                    note,
                    mandate,
                    said.most,
                    currency.code(),
                    said.rhythm.as_str(),
                    ends,
                    said.mandate_ref.as_str(),
                );
                tx.run::<InsertPayee>(terms).await?;
                let debit = (
                    id,
                    party,
                    payee,
                    reference,
                    content,
                    said.mandate_ref.as_str(),
                    said.amount.minor_units(),
                    currency.code(),
                    day,
                );
                tx.run::<InsertDebit>(debit).await?;
                publish(tx, id).await
            })
        })
        .await
    }

    /// Records that the network gave a debit back; `false` where it was not open for that.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn debit_given_back(
        &self,
        ctx: &mut Context,
        external_ref: &str,
    ) -> Result<bool, kit_contract::Refusal<PaymentError>> {
        self.boundaries.step_boundary(Boundary::new(
            "payment.DebitGivenBack",
            "debit_given_back",
            Moment::BeforeChange,
        ));
        let done = ctx
            .transaction_boxed(Cause::operation("payment.DebitGivenBack"), |tx| {
                Box::pin(async move {
                    Ok::<_, Fault>(tx.run::<DebitNetworkBack>((external_ref,)).await?)
                })
            })
            .await?;
        Ok(done == 1)
    }

    /// Moves every debit that has something to do, at most `limit`. To be called by a timer.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn run_debits(
        &self,
        ctx: &mut Context,
        limit: u16,
    ) -> Result<(), kit_contract::Refusal<PaymentError>> {
        let days = self.outside.rules().debit_notice_days;
        let today = self.clock.now().to_string();
        let today = today.get(..10).and_then(|t| CalendarDate::parse(t).ok());
        let today = today.ok_or(Fault::Damaged("time"))?;
        // Without the calendar every announced debit is checked: the customer is told
        // earlier, never later.
        let until = self.outside.notice_until(today, days).await.ok();
        let until = until.as_ref().map(ToString::to_string);
        let until = until.as_deref();
        let limit = i64::from(limit.clamp(1, 500));
        let params = (self.now(), i32::from(days), limit, until);
        let open = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<DebitWork>(params).await?) })
            })
            .await?;
        // One debit that fails, say by a block in the same moment, holds back no other.
        let mut failed = Ok(());
        for (id,) in open {
            let moved = self.move_debit(ctx, id).await;
            failed = failed.and(moved);
        }
        Ok(failed?)
    }

    async fn move_debit(&self, ctx: &mut Context, id: RowId) -> Result<(), Fault> {
        let debit = self.debit(ctx, id).await?;
        if field(&debit, "state")? == "announced" {
            self.foretell(ctx, id, &debit).await?;
            let today = self.clock.now().to_string();
            if field(&debit, "day")? <= today.get(..10).ok_or(Fault::Damaged("time"))? {
                self.decide(ctx, id, &debit).await?;
            }
        }
        let debit = self.debit(ctx, id).await?;
        if of(&debit, "claimed").as_bool() == Some(true) && field(&debit, "state")? == "executed" {
            // A return that did not come through is tried again with its key.
            self.give_back(ctx, id, &debit).await.ok();
        }
        let debit = self.debit(ctx, id).await?;
        self.tell_end(ctx, id, &debit).await
    }

    async fn news(&self, id: RowId, debit: &Value, news: DebitNews) -> Result<bool, Fault> {
        let key = self.keys.short(
            "debit-news",
            &[id.as_bytes(), format!("{news:?}").as_bytes()],
        );
        let (party, name) = (field(debit, "party")?, field(debit, "nameRef")?);
        let (amount, day) = (sum(debit, "amount")?, field(debit, "day")?);
        let sent = self.outside.debit_news(party, news, name, amount, day, key);
        Ok(sent.await.is_ok())
    }

    async fn told(&self, ctx: &mut Context, id: RowId, what: [bool; 3]) -> Result<(), Fault> {
        let [coming, missing, end] = what;
        self.boundaries
            .step_boundary(Boundary::new(RUN, "told", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(RUN), |tx| {
            Box::pin(async move {
                Ok::<_, Fault>(tx.run::<DebitTold>((id, coming, missing, end)).await?)
            })
        })
        .await?;
        Ok(())
    }

    /// The request to confirm, and the warning that money is missing (PMT-080, PMT-085).
    async fn foretell(&self, ctx: &mut Context, id: RowId, debit: &Value) -> Result<(), Fault> {
        if of(debit, "comingTold").as_bool() == Some(false) {
            let news = if field(debit, "payee")? == "asked" {
                DebitNews::Confirm
            } else {
                DebitNews::Coming
            };
            if self.news(id, debit, news).await? {
                self.told(ctx, id, [true, false, false]).await?;
            }
        }
        if of(debit, "missingTold").as_bool() == Some(false) && *of(debit, "sent") == json!(false) {
            let amount = sum(debit, "amount")?;
            let currency = amount.currency();
            let has = self
                .outside
                .available(field(debit, "party")?, currency.code());
            if has.await.is_ok_and(|has| has < amount.minor_units())
                && self.news(id, debit, DebitNews::Missing).await?
            {
                self.told(ctx, id, [false, true, false]).await?;
            }
        }
        Ok(())
    }

    /// Claims the debit under the guard of the database, or refuses it; then submits.
    async fn decide(&self, ctx: &mut Context, id: RowId, debit: &Value) -> Result<(), Fault> {
        let rules = self.outside.rules();
        let without = rules.debits_without_confirmation && field(debit, "payee")? == "asked";
        let sent = of(debit, "sent").as_bool() == Some(true);
        let class = match of(debit, "class").as_str() {
            Some(class) => class.to_owned(),
            None if without => "debit".to_owned(),
            None => "mandate".to_owned(),
        };
        let mandate = field(debit, "mandate")?.to_owned();
        if !sent {
            let mut cap = rules.debit_max;
            if class == "debit" {
                // Without the answer the debit waits: it never runs above the choice of a customer.
                let Ok(own) = self.outside.own_debit_max(field(debit, "party")?).await else {
                    return Ok(());
                };
                cap = own.map_or(cap, |own| own.min(cap));
            }
            let (class, mandate) = (class.as_str(), mandate.as_str());
            let allowed = rules.debits_allowed;
            self.boundaries
                .step_boundary(Boundary::new(RUN, "decide", Moment::BeforeChange));
            let claimed = ctx
                .transaction_boxed(Cause::operation(RUN), |tx| {
                    Box::pin(async move {
                        let why = tx.optional::<DebitReason>((id, class, cap)).await?;
                        let why = why.ok_or(Fault::Damaged("debit"))?.0;
                        let why = why.or((!allowed).then(|| "off".to_owned()));
                        if let Some(why) = why {
                            refuse_row(tx, id, &why).await?;
                            return Ok::<_, Fault>(false);
                        }
                        let claim = (id, class, cap, mandate);
                        Ok(tx.run::<DebitSend>(claim).await? == 1)
                    })
                })
                .await?;
            if !claimed {
                return Ok(());
            }
        }
        self.submit(ctx, id, debit, (class == "mandate").then_some(mandate))
            .await
    }

    /// Sends a claimed debit to the books and records what became of it.
    async fn submit(
        &self,
        ctx: &mut Context,
        id: RowId,
        debit: &Value,
        mandate_id: Option<String>,
    ) -> Result<(), Fault> {
        let rules = self.outside.rules();
        let order = DebitOrder {
            debit_id: uuid(*id.as_bytes())?.as_str().to_owned(),
            party_id: field(debit, "party")?.to_owned(),
            mandate_id,
            mandate_ref: field(debit, "mandateRef")?.to_owned(),
            amount: sum(debit, "amount")?,
        };
        let key = self.keys.short("debit-move", &[id.as_bytes()]);
        let outcome = &self.outside.execute_debit(key, &order).await;
        let now = self.now();
        let days = i32::from(rules.debit_refund_days);
        let months = i32::from(rules.debit_unauthorised_months);
        self.boundaries
            .step_boundary(Boundary::new(RUN, "submit", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(RUN), |tx| {
            Box::pin(async move {
                match outcome {
                    DebitSent::Taken(movement) => {
                        let done = (now, id, movement.as_str(), days, months);
                        if tx.run::<DebitExecuted>(done).await? == 1 {
                            publish(tx, id).await?;
                        }
                    }
                    DebitSent::Unfunded => refuse_row(tx, id, "funds").await?,
                    DebitSent::Refused => refuse_row(tx, id, "refused").await?,
                    // Stays claimed: the same key is sent again.
                    DebitSent::Unknown => {}
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// The refusal goes to the network first; the customer is told of both ends.
    async fn tell_end(&self, ctx: &mut Context, id: RowId, debit: &Value) -> Result<(), Fault> {
        if of(debit, "endTold").as_bool() != Some(false) {
            return Ok(());
        }
        let news = match field(debit, "state")? {
            "executed" => DebitNews::Executed,
            "refused" => {
                let key = self.keys.short("debit-refuse", &[id.as_bytes()]);
                let (external, reason) = (field(debit, "ref")?, field(debit, "reason")?);
                let refused = self
                    .outside
                    .refuse_at_network(external, network_code(reason), key);
                if refused.await.is_err() {
                    return Ok(());
                }
                DebitNews::Refused
            }
            _ => return Ok(()),
        };
        if self.news(id, debit, news).await? {
            self.told(ctx, id, [false, false, true]).await?;
        }
        Ok(())
    }

    /// Returns a claimed debit completely; one key for each debit, so it returns once.
    pub(crate) async fn give_back(
        &self,
        ctx: &mut Context,
        id: RowId,
        debit: &Value,
    ) -> Result<(), Fault> {
        let key = self.keys.short("debit-return", &[id.as_bytes()]);
        let movement = field(debit, "movement")?;
        let returned = self.outside.give_back(key, movement, sum(debit, "amount")?);
        let returned = returned.await.map_err(|_| {
            Fault::General(kit_errors::GeneralError::DependencyUnavailable {
                after: core::time::Duration::from_secs(5),
            })
        })?;
        let returned = returned.as_str();
        self.boundaries.step_boundary(Boundary::new(
            "payment.ReclaimDebit",
            "give_back",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("payment.ReclaimDebit"), |tx| {
            Box::pin(async move { Ok::<_, Fault>(tx.run::<DebitGivenBack>((id, returned)).await?) })
        })
        .await?;
        Ok(())
    }
}
