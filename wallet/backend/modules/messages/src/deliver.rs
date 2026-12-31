// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Handing over: a delivery is claimed in one transaction, the provider is called outside of
//! any, and the answer is written in a second one. A stop in between is found by the next
//! claim, which asks the provider before anything is sent again.

use core::time::Duration;
use std::sync::Arc;
use tokio::sync::Mutex;

use kit_contract::{Code, Language, PersonalText};
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MessageId, PartyId};
use kit_jobs::{Step, Stopping, repeat_until};

use crate::effects::Campaign;
use crate::fault::Fault;
use crate::gate::{Own, local_seconds};
use crate::ports::{Answer, Parcel, Provider, Reach, Rule, Standing};
use crate::queries::{Claim, Claimed, Expire, Outcome, TakeOffer};
use crate::texts::Order;
use crate::{MessageChannel, MessageModule, MessageTopic, tell};

/// Between two looks for work.
const PAUSE: Duration = Duration::from_millis(500);
/// Deliveries of one look.
const PAGE: u32 = 100;

pub(crate) const CHANNELS: [MessageChannel; 4] = [
    MessageChannel::Push,
    MessageChannel::Sms,
    MessageChannel::Email,
    MessageChannel::Voice,
];

/// A claimed delivery with its values read.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one column of the delivery"
)]
struct Held {
    id: RowId,
    message: MessageId,
    channel: MessageChannel,
    number: i32,
    attempt: u32,
    claim: i32,
    called: bool,
    party: PartyId,
    key: Code,
    topic: MessageTopic,
    closure: bool,
    language: Language,
    release: String,
    sealed: Vec<u8>,
    resend: bool,
    previous: bool,
}

/// What became of one try.
struct Tried {
    outcome: &'static str,
    provider: String,
    reference: String,
    hash: Vec<u8>,
    providers: usize,
    sms_parts: u32,
}

fn read(row: Claimed) -> Option<Held> {
    let (
        id,
        channel,
        number,
        attempt,
        claim,
        called,
        party,
        key,
        topic,
        closure,
        lang,
        release,
        sealed,
        resend,
        previous,
    ) = row;
    let topics = [
        MessageTopic::Security,
        MessageTopic::Money,
        MessageTopic::Service,
        MessageTopic::Offers,
    ];
    Some(Held {
        id,
        message: MessageId::from_bytes(*id.as_bytes()).ok()?,
        channel: CHANNELS.into_iter().find(|c| c.code() == channel)?,
        number,
        attempt: u32::try_from(attempt).ok()?,
        claim,
        called,
        party: PartyId::from_bytes(*party.as_bytes()).ok()?,
        key: Code::parse(&key).ok()?,
        topic: topics.into_iter().find(|t| t.code() == topic)?,
        closure,
        language: Language::parse(&lang).ok()?,
        release,
        sealed,
        resend,
        previous,
    })
}

fn word(answer: &Answer) -> &'static str {
    match answer {
        Answer::Accepted(_) => "accepted",
        Answer::Refused => "refused",
        Answer::NotReceived => "not_received",
        Answer::Unclear => "unclear",
    }
}

fn seconds(time: Duration) -> i64 {
    i64::try_from(time.as_secs()).unwrap_or(i64::MAX)
}

impl MessageModule {
    pub(crate) fn of(&self, channel: MessageChannel) -> Vec<Arc<dyn Provider>> {
        let all = self.providers.iter();
        all.filter(|p| p.channel() == channel).cloned().collect()
    }

    /// The time after which a gateway drops a text of this topic (`MSG-018`).
    pub(crate) fn within(&self, topic: MessageTopic) -> Instant {
        let now = self.clock.now();
        let span = seconds(self.book.timing().expiry(topic)).saturating_mul(1000);
        Instant::from_unix_millis(now.unix_millis().saturating_add(span)).unwrap_or(now)
    }

    /// The answer of a provider, `Unclear` if it takes too long.
    pub(crate) async fn bounded(&self, call: crate::Waiting<'_, Answer>) -> Answer {
        let limit = self.book.timing().provider_timeout;
        let answer = tokio::time::timeout(limit, call).await;
        answer.unwrap_or(Answer::Unclear)
    }

    /// Ends what is too old, then hands over one delivery that is due; false if there is none.
    ///
    /// # Errors
    /// A database error; what was claimed is then asked about after its lease.
    pub async fn deliver_next(
        &self,
        ctx: &mut Context,
    ) -> Result<bool, kit_contract::Refusal<crate::MessageError>> {
        Ok(self.next(ctx).await?)
    }

    async fn next(&self, ctx: &mut Context) -> Result<bool, Fault> {
        let timeout = self.book.timing().provider_timeout;
        let lease = seconds(timeout.saturating_mul(2)).saturating_add(5);
        let boundary = Boundary::new("message.Next", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let row = ctx
            .transaction_boxed(Cause::operation("message.Send"), |tx| {
                Box::pin(async move {
                    tx.optional::<Expire>(()).await?;
                    Ok::<_, Fault>(tx.optional::<Claim>((lease,)).await?)
                })
            })
            .await?;
        let Some(row) = row else { return Ok(false) };
        let held = read(row).ok_or(Fault::Damaged("delivery"))?;
        if let Some(tried) = self.attempt(ctx, &held).await? {
            self.note(ctx, &held, &tried).await?;
        }
        Ok(true)
    }

    /// Why nothing is handed over now.
    fn barred(&self, held: &Held, rule: &Rule, reach: &Reach, own: &Own) -> Option<&'static str> {
        let serious = matches!(held.topic, MessageTopic::Security | MessageTopic::Money);
        let offers = held.topic == MessageTopic::Offers;
        let (push, sms, _) = own.reach(rule, reach);
        let wanted = held.resend || own.wants(rule, held.channel);
        Some(match reach.standing {
            Standing::Deceased => "party_deceased",
            Standing::Erased => "party_erased",
            Standing::Closed if !(serious && held.closure) => "party_closed",
            _ if offers && !reach.marketing => "no_consent",
            _ if !wanted || (offers && !own.marketing_on) => "switched_off",
            _ => match held.channel {
                MessageChannel::Push if !push => "no_address",
                MessageChannel::Sms | MessageChannel::Voice
                    if !(sms || (held.previous && reach.previous_sms) || held.resend) =>
                {
                    "no_address"
                }
                MessageChannel::Sms if offers && self.budget_used(own) => "budget_exhausted",
                MessageChannel::Email if !held.previous && !own.email_confirmed => {
                    "email_unconfirmed"
                }
                _ => return None,
            },
        })
    }

    /// Whether this offer is still one of the number of the day.
    async fn within_offers(
        &self,
        ctx: &mut Context,
        held: &Held,
        reach: &Reach,
    ) -> Result<bool, Fault> {
        let party = RowId::new(held.party.to_bytes());
        let day = local_seconds(reach, self.clock.now().unix_millis());
        let limit = i32::try_from(self.book.timing().offers_per_day).unwrap_or(0);
        let id = held.id;
        let boundary = Boundary::new("message.WithinOffers", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("message.Send"), |tx| {
            Box::pin(async move {
                let taken = tx.optional::<TakeOffer>((party, day, id, limit)).await?;
                Ok::<_, Fault>(taken == Some((true,)))
            })
        })
        .await
    }

    /// The parcel, or why there is none. Nothing while the person is unknown: the delivery
    /// then waits for its lease to end.
    async fn prepare(
        &self,
        ctx: &mut Context,
        held: &Held,
        provider: &Arc<dyn Provider>,
        key: String,
    ) -> Result<Option<Result<(Parcel, Option<RowId>), &'static str>>, Fault> {
        // A campaign that was paused after the claim hands nothing over; one that was stopped
        // records that nothing left.
        match self.live(ctx, held.id).await? {
            Campaign::Running => {}
            Campaign::Paused => return Ok(None),
            Campaign::Stopped => return Ok(Some(Err("campaign_stopped"))),
        }
        let Ok(Some(reach)) = self.people.reach(held.party).await else {
            return Ok(None);
        };
        self.remember(ctx, held.party, &reach).await?;
        let Some(rule) = self.book.rule_of(held.key.as_str()) else {
            return Ok(Some(Err("unrenderable")));
        };
        let own = self.own(ctx, held.party, held.topic).await?;
        if let Some(reason) = self.barred(held, &rule, &reach, &own) {
            return Ok(Some(Err(reason)));
        }
        let Some(text) = self.text_of(held, &rule, own.detail).await? else {
            return Ok(Some(Err("unrenderable")));
        };
        if held.channel == MessageChannel::Email && !self.domain_ok(ctx, provider).await? {
            return Ok(Some(Err("domain_not_authenticated")));
        }
        if held.topic == MessageTopic::Offers && !self.within_offers(ctx, held, &reach).await? {
            return Ok(Some(Err("offer_limit")));
        }
        let mut parcel = Parcel {
            key,
            party: Some(held.party),
            number: None,
            text: PersonalText::new(text),
            again: held.resend,
            push_token: None,
            previous: held.previous,
            cash: rule.cash,
            code: false,
            until: self.within(held.topic),
        };
        let mut device = None;
        if let (MessageChannel::Push, Some((id, sealed))) = (held.channel, &own.push) {
            parcel.push_token = Some(PersonalText::new(self.token_of(*id, sealed)?));
            device = Some(*id);
        }
        Ok(Some(Ok((parcel, device))))
    }

    async fn attempt(&self, ctx: &mut Context, held: &Held) -> Result<Option<Tried>, Fault> {
        let providers = self.of(held.channel);
        let mut tried = Tried {
            outcome: "refused",
            provider: String::new(),
            reference: String::new(),
            hash: Vec::new(),
            providers: providers.len(),
            sms_parts: 0,
        };
        let per_provider = self.book.timing().tries.max(1);
        let index = held.attempt.checked_div(per_provider).unwrap_or(0);
        let Some(provider) = usize::try_from(index).ok().and_then(|i| providers.get(i)) else {
            return Ok(Some(tried));
        };
        provider.name().clone_into(&mut tried.provider);
        let key = format!("{}:{}:{}", held.message, held.channel.code(), held.number);
        let mut device = None;
        // What was handed to the provider before is asked about, whoever the person is now.
        let answer = if held.called {
            self.bounded(provider.status(&key)).await
        } else {
            let (parcel, to) = match self.prepare(ctx, held, provider, key).await? {
                None => return Ok(None),
                Some(Err(reason)) => {
                    tried.outcome = reason;
                    return Ok(Some(tried));
                }
                Some(Ok(ready)) => ready,
            };
            device = to;
            // A stop that arrived while the text was made reaches this call too.
            match self.live(ctx, held.id).await? {
                Campaign::Running => {}
                Campaign::Paused => return Ok(None),
                Campaign::Stopped => {
                    tried.outcome = "campaign_stopped";
                    return Ok(Some(tried));
                }
            }
            let text = crate::seal::text(&parcel.text);
            tried.hash = self.keys.hash("rendered", &[&text]);
            if held.channel == MessageChannel::Sms {
                tried.sms_parts = crate::content::sms_parts(&text);
            }
            let boundary = Boundary::new("message.Attempt", "send", Moment::BeforeSending);
            self.boundaries.step_boundary(boundary);
            self.bounded(provider.send(&parcel)).await
        };
        tried.outcome = word(&answer);
        match answer {
            Answer::Accepted(reference) => reference.as_str().clone_into(&mut tried.reference),
            Answer::Refused => {
                if let Some(device) = device {
                    self.push_failed(ctx, device).await?;
                }
            }
            _ => {}
        }
        Ok(Some(tried))
    }

    async fn text_of(
        &self,
        held: &Held,
        rule: &Rule,
        detail: bool,
    ) -> Result<Option<String>, Fault> {
        let values = self.keys.open(held.id, &held.sealed)?;
        let order = Order {
            rule,
            release: &held.release,
            language: &held.language,
            channel: held.channel,
            values: &values,
            own: Some(held.party),
            detail,
            code: None,
        };
        Ok(self.compose(&order).await.ok())
    }

    async fn note(&self, ctx: &mut Context, held: &Held, tried: &Tried) -> Result<(), Fault> {
        let timing = self.book.timing();
        let (pause, per_provider) = (seconds(timing.retry_pause), timing.tries.max(1));
        let per_provider = i32::try_from(per_provider).unwrap_or(i32::MAX);
        let providers = i32::try_from(tried.providers).unwrap_or(i32::MAX);
        let boundary = Boundary::new("message.Note", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("message.Send"), |tx| {
            Box::pin(async move {
                let params = (
                    held.id,
                    held.channel.code(),
                    held.number,
                    held.claim,
                    tried.outcome,
                    &*tried.provider,
                    &*tried.reference,
                    &*tried.hash,
                    pause,
                    per_provider,
                    providers,
                );
                let done = tx.optional::<Outcome>(params).await?;
                let (word,) = done.ok_or(Fault::Damaged("outcome"))?;
                if tried.outcome == "accepted" {
                    self.count_cost(tx, tried.sms_parts).await?;
                    let what = (held.topic, held.channel);
                    tell::sent(tx, held.message, held.party, held.key.clone(), what).await?;
                }
                tell::ended(tx, held.message, held.channel, &word).await?;
                self.watch_campaign(tx, held.id).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// One step of the work that no caller waits for: the daily check, the campaigns, and one
    /// delivery. Whether there may be more to hand over.
    ///
    /// # Errors
    /// The first fault. What was claimed is taken up again.
    pub async fn work(
        &self,
        ctx: &mut Context,
        checked: &Mutex<Option<i64>>,
    ) -> Result<bool, kit_contract::Refusal<crate::MessageError>> {
        // What one person waits for comes before a campaign (`MSG-062`).
        if self.deliver_next(ctx).await? {
            return Ok(true);
        }
        self.daily(ctx, checked).await?;
        self.work_campaigns(ctx).await?;
        Ok(false)
    }

    /// Hands over what is due until the program stops. `context` makes the connections and
    /// `trouble` hears of every fault.
    pub async fn run(
        self: Arc<Self>,
        stopping: Stopping,
        context: impl Fn() -> Context + Send + Sync,
        trouble: impl Fn(&kit_contract::Refusal<crate::MessageError>) + Send + Sync,
    ) {
        let (module, context, trouble) = (&self, &context, &trouble);
        let checked = Mutex::new(None);
        let checked = &checked;
        repeat_until(stopping, PAUSE, || {
            let mut ctx = context();
            async move {
                if let Err(fault) = module.daily(&mut ctx, checked).await {
                    trouble(&fault);
                }
                if let Err(fault) = module.work_campaigns(&mut ctx).await {
                    trouble(&fault);
                }
                for _ in 0..PAGE {
                    match module.deliver_next(&mut ctx).await {
                        Ok(true) => {}
                        Ok(false) => break,
                        Err(fault) => {
                            trouble(&fault);
                            break;
                        }
                    }
                }
                Step::Idle
            }
        })
        .await;
    }
}
