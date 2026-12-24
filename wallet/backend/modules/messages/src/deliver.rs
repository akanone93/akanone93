// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Handing over: a delivery is claimed in one transaction, the provider is called outside of
//! any, and the answer is written in a second one. A stop in between is found by the next
//! claim, which asks the provider before anything is sent again.

use core::time::Duration;
use std::sync::Arc;

use kit_contract::{Code, Language, PersonalText};
use kit_db::{Cause, Context, RowId};
use kit_ids::{MessageId, PartyId};
use kit_jobs::{Step, Stopping, repeat_until};

use crate::fault::Fault;
use crate::ports::{Answer, Parcel, Provider, Standing};
use crate::queries::{Claim, Claimed, DomainOk, Expire, Outcome};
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
}

/// What became of one try.
struct Tried {
    outcome: &'static str,
    provider: String,
    reference: String,
    hash: Vec<u8>,
    providers: usize,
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

    /// Nothing while the person is unknown: the delivery then waits for its lease to end.
    async fn domain_ok(
        &self,
        ctx: &mut Context,
        provider: &Arc<dyn Provider>,
    ) -> Result<bool, Fault> {
        let name = provider.name().to_owned();
        let found = ctx
            .read_boxed(|tx| {
                let name = &name;
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<DomainOk>((name,)).await?) })
            })
            .await?;
        Ok(found == Some((true,)))
    }

    async fn attempt(&self, ctx: &mut Context, held: &Held) -> Result<Option<Tried>, Fault> {
        let providers = self.of(held.channel);
        let mut tried = Tried {
            outcome: "refused",
            provider: String::new(),
            reference: String::new(),
            hash: Vec::new(),
            providers: providers.len(),
        };
        let per_provider = self.book.timing().tries.max(1);
        let index = held.attempt.checked_div(per_provider).unwrap_or(0);
        let Some(provider) = usize::try_from(index).ok().and_then(|i| providers.get(i)) else {
            return Ok(Some(tried));
        };
        provider.name().clone_into(&mut tried.provider);
        let key = format!("{}:{}:{}", held.message, held.channel.code(), held.number);
        // What was handed to the provider before is asked about, whoever the person is now.
        let answer = if held.called {
            self.bounded(provider.status(&key)).await
        } else {
            let Some(reach) = self.people.reach(held.party).await else {
                return Ok(None);
            };
            let serious = matches!(held.topic, MessageTopic::Security | MessageTopic::Money);
            tried.outcome = match reach.standing {
                Standing::Deceased => "party_deceased",
                Standing::Erased => "party_erased",
                Standing::Closed if !(serious && held.closure) => "party_closed",
                _ => "unrenderable",
            };
            if tried.outcome != "unrenderable" {
                return Ok(Some(tried));
            }
            let Some(text) = self.text_of(held).await? else {
                return Ok(Some(tried));
            };
            if held.channel == MessageChannel::Email && !self.domain_ok(ctx, provider).await? {
                tried.outcome = "domain_not_authenticated";
                return Ok(Some(tried));
            }
            tried.hash = self.keys.hash("rendered", &[&text]);
            let parcel = Parcel {
                key,
                party: Some(held.party),
                number: None,
                text: PersonalText::new(text),
                again: held.resend,
                push_token: None,
                previous: false,
                cash: self.book.rule_of(held.key.as_str()).is_some_and(|r| r.cash),
            };
            self.bounded(provider.send(&parcel)).await
        };
        tried.outcome = word(&answer);
        if let Answer::Accepted(reference) = answer {
            reference.as_str().clone_into(&mut tried.reference);
        }
        Ok(Some(tried))
    }

    async fn text_of(&self, held: &Held) -> Result<Option<String>, Fault> {
        let values = self.keys.open(held.id, &held.sealed)?;
        let Some(rule) = self.book.rule_of(held.key.as_str()) else {
            return Ok(None);
        };
        let order = Order {
            rule: &rule,
            release: &held.release,
            language: &held.language,
            channel: held.channel,
            values: &values,
            own: Some(held.party),
            detail: false,
            code: None,
        };
        Ok(self.compose(&order).await.ok())
    }

    async fn note(&self, ctx: &mut Context, held: &Held, tried: &Tried) -> Result<(), Fault> {
        let timing = self.book.timing();
        let (pause, per_provider) = (seconds(timing.retry_pause), timing.tries.max(1));
        let per_provider = i32::try_from(per_provider).unwrap_or(i32::MAX);
        let providers = i32::try_from(tried.providers).unwrap_or(i32::MAX);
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
                    let what = (held.topic, held.channel);
                    tell::sent(tx, held.message, held.party, held.key.clone(), what).await?;
                }
                tell::ended(tx, held.message, held.channel, &word).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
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
        repeat_until(stopping, PAUSE, || {
            let mut ctx = context();
            async move {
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
