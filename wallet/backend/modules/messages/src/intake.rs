// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Making messages: one for one origin, person and key, stored with every planned delivery
//! before any provider is called.

use core::time::Duration;

use kit_contract::{Code, Hash, Language, Token, Wire};
use kit_db::{At, Cause, Context, Reason, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{MessageId, PartyId};
use kit_jobs::Plan;

use crate::cards::with_card;
use crate::content;
use crate::fault::Fault;
use crate::ports::Silent;
use crate::ports::{FileFacts, Happening, Reach, Rule, Standing, Step};
use crate::queries::{
    FailMessage, FindMessage, InsertDelivery, InsertDocument, InsertMessage, InsertWithheld,
    PutFact, QueueMessage, Settle,
};
use crate::texts::Order;
use crate::{MessageChannel, MessageError, MessageModule, MessageTopic, MessageValue, Storage};

const WITHHELD: Plan = Plan::new("messages.Withheld");

/// The bytes of a hash that is written in hex.
fn unhex(hash: &Hash) -> Option<Vec<u8>> {
    let text = hash.to_string();
    let pairs = text.as_bytes().chunks(2);
    pairs
        .map(|pair| u8::from_str_radix(core::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

/// Tells staff of a fault once for each thing it is about.
pub(crate) async fn alert(
    tx: &mut Tx<'_>,
    about: &str,
    what: &str,
    reason: &'static str,
) -> Result<(), Fault> {
    let entry = format!("{about}:{what}");
    kit_jobs::report(
        tx,
        Storage,
        &WITHHELD,
        entry,
        what.as_bytes(),
        Reason::new(reason),
    )
    .await?;
    Ok(())
}

/// One message that is asked for.
pub(crate) struct Wish<'a> {
    pub(crate) origin: String,
    /// The keyed hash of what was asked, so that a key is not used for something else.
    pub(crate) content: Vec<u8>,
    pub(crate) party: PartyId,
    pub(crate) subject: &'a str,
    pub(crate) happened: i64,
    pub(crate) values: &'a [MessageValue],
    /// The documents of the message, as they are stored now.
    pub(crate) documents: &'a [(Token, FileFacts)],
    /// The campaign of a bulk message and the release that was approved.
    pub(crate) campaign: Option<(RowId, &'a str)>,
}

/// A message that is ready to be stored.
struct Draft {
    language: Language,
    release: String,
    values: Vec<MessageValue>,
    steps: Vec<(Step, Duration)>,
    /// The language of the person, if a text in it is missing.
    untranslated: Option<Language>,
    /// What was known of the person.
    fact: (&'static str, bool, bool),
    /// The end of the quiet hours, if they run.
    quiet: Duration,
    /// The person chose no outside channel.
    switched_off: bool,
    previous: (bool, bool),
}

/// What a wish came to.
pub(crate) enum Made {
    Message(MessageId),
    /// Nothing was made, and why is stored.
    Withheld(Fault),
}

fn row_of_party(party: PartyId) -> RowId {
    RowId::new(party.to_bytes())
}

fn seconds(time: Duration) -> i64 {
    i64::try_from(time.as_secs()).unwrap_or(i64::MAX)
}

/// Why this party gets nothing by this rule.
fn barred(rule: &Rule, reach: &Reach) -> Option<(&'static str, MessageError)> {
    let serious = matches!(rule.topic, MessageTopic::Security | MessageTopic::Money);
    let reason = match reach.standing {
        Standing::Deceased => "party_deceased",
        Standing::Erased => "party_erased",
        Standing::Closed if !(serious && rule.closure) => "party_closed",
        _ if rule.topic == MessageTopic::Offers && !reach.marketing => {
            return Some(("no_consent", MessageError::MarketingConsentMissing));
        }
        _ => return None,
    };
    Some((reason, MessageError::NoChannel))
}

/// The channels that can be used.
#[derive(Clone, Copy)]
struct Can {
    push: bool,
    sms: bool,
    email: bool,
}

fn has(can: Can, channel: MessageChannel) -> bool {
    match channel {
        MessageChannel::Push => can.push,
        MessageChannel::Sms | MessageChannel::Voice => can.sms,
        MessageChannel::Email => can.email,
        MessageChannel::Inbox => false,
    }
}

/// The outside deliveries of a rule for this person, each with its wait.
fn plan(rule: &Rule, can: Can, wait: Duration) -> Vec<(Step, Duration)> {
    let serious = matches!(rule.topic, MessageTopic::Security | MessageTopic::Money);
    let mut steps = rule.steps.clone();
    let names = |steps: &[Step], channel| steps.iter().any(|step| step.channel == channel);
    let pushed = names(&steps, MessageChannel::Push);
    let needs_sms = pushed && (rule.critical || serious);
    if needs_sms && !names(&steps, MessageChannel::Sms) {
        steps.push(Step {
            channel: MessageChannel::Sms,
            after_push: true,
        });
    }
    steps
        .into_iter()
        .filter(|step| has(can, step.channel))
        .map(|mut step| {
            // Without a push there is nothing to wait for.
            step.after_push = pushed
                && can.push
                && !rule.critical
                && step.channel != MessageChannel::Push
                && (step.after_push || (serious && step.channel == MessageChannel::Sms));
            let wait = if step.after_push {
                wait
            } else {
                Duration::ZERO
            };
            (step, wait)
        })
        .collect()
}

impl MessageModule {
    /// Makes the messages of an event, one for each rule and person it names. Each is stored
    /// on its own; a repeat of the event makes nothing twice.
    ///
    /// # Errors
    /// The first fault: `WLT-2250` or `WLT-2251` for a rule whose text or value is wrong,
    /// which is then parked and reported to staff, or an error of the database.
    pub async fn take_event(
        &self,
        ctx: &mut Context,
        happening: &Happening,
    ) -> Result<Vec<MessageId>, kit_contract::Refusal<MessageError>> {
        let mut made = Vec::new();
        let mut first_fault = None;
        let rules = self.book.rules(&happening.event);
        let card = self.card_of(&rules, happening.card).await;
        for rule in rules {
            let values = with_card(&rule, &happening.values, card.as_ref());
            let persons = happening
                .persons
                .iter()
                .filter(|(role, _)| *role == rule.to);
            for (_, party) in persons {
                let wish = Wish {
                    origin: format!("event:{}", happening.id),
                    content: self.keys.hash("event", &[&happening.id]),
                    party: *party,
                    subject: &happening.subject,
                    happened: happening.at.unix_millis(),
                    values: &values,
                    documents: &[],
                    campaign: None,
                };
                match self.make(ctx, &rule, wish).await? {
                    Made::Message(id) => made.push(id),
                    Made::Withheld(Fault::Own(
                        error @ (MessageError::TemplateUnknown | MessageError::PlaceholderInvalid),
                    )) => {
                        first_fault.get_or_insert(Fault::Own(error));
                    }
                    Made::Withheld(_) => {}
                }
            }
        }
        first_fault.map_or(Ok(made), |fault| Err(fault.into()))
    }

    /// Renders every text of the message, then stores it or why it is withheld.
    pub(crate) async fn make(
        &self,
        ctx: &mut Context,
        rule: &Rule,
        wish: Wish<'_>,
    ) -> Result<Made, Fault> {
        let mut own = self.own(ctx, wish.party, rule.topic).await?;
        // Nothing is stored and the caller repeats: nobody is unknown because `parties` is silent.
        let reach = self.people.reach(wish.party).await;
        let reach = reach.map_err(|Silent| {
            Fault::General(GeneralError::DependencyUnavailable {
                after: Duration::from_secs(5),
            })
        })?;
        let draft = self.draft(rule, &wish, (reach, &mut own)).await;
        let boundary = Boundary::new("message.Make", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("message.Send"), |tx| {
            let (draft, wish) = (&draft, &wish);
            Box::pin(async move {
                Ok::<_, Fault>(match draft {
                    Ok(draft) => Made::Message(self.store(tx, rule, wish, draft).await?),
                    Err((reason, error)) => {
                        self.withhold(tx, rule, wish, reason).await?;
                        Made::Withheld(Fault::Own(error.clone()))
                    }
                })
            })
        })
        .await
    }

    async fn draft(
        &self,
        rule: &Rule,
        wish: &Wish<'_>,
        (reach, own): (Option<Reach>, &mut crate::gate::Own),
    ) -> Result<Draft, (&'static str, MessageError)> {
        let unknown = ("party_unknown", MessageError::NoChannel);
        let reach = reach.ok_or(unknown)?;
        if let Some(barred) = barred(rule, &reach) {
            return Err(barred);
        }
        let (push, sms, email) = own.reach(rule, &reach);
        let can = Can { push, sms, email };
        let timing = self.book.timing();
        let mut steps = plan(rule, can, timing.push_wait);
        let offers = rule.topic == MessageTopic::Offers;
        let by_sms = steps.iter().any(|(s, _)| s.channel == MessageChannel::Sms);
        if offers && by_sms && self.budget_used(own) {
            return Err(("budget_exhausted", MessageError::BudgetExhausted));
        }
        let chosen_off =
            rule.steps.iter().all(|s| !own.wants(rule, s.channel)) || (offers && !own.marketing_on);
        // Voice only where a connector offers it (MSG-014).
        steps.retain(|(step, _)| {
            step.channel != MessageChannel::Voice || !self.of(step.channel).is_empty()
        });
        let release = wish
            .campaign
            .map_or_else(|| self.book.release(), |(_, release)| release.to_owned());
        let mut channels: Vec<_> = steps.iter().map(|(step, _)| step.channel).collect();
        if channels.is_empty() {
            channels.push(MessageChannel::Inbox);
        }
        let key = rule.template_key.as_str();
        let mut language = reach.language.clone();
        let complete = |language: &Language| {
            let mut all = channels.iter();
            all.all(|channel| {
                let text = self.book.text(&release, key, *channel, language);
                text.is_some_and(|text| self.card_covered(rule, &release, language, &text))
            })
        };
        let mut untranslated = None;
        if !complete(&language) {
            untranslated = Some(language);
            language = self.book.default_language();
        }
        let mut values = Vec::new();
        for channel in channels {
            let order = Order {
                rule,
                release: &release,
                language: &language,
                channel,
                values: wish.values,
                own: Some(wish.party),
                detail: own.detail,
                code: None,
            };
            self.compose(&order).await.map_err(|error| {
                let reason = match error {
                    MessageError::TemplateUnknown => "template_unknown",
                    MessageError::UnsafeText => "unsafe_text",
                    _ => "placeholder_invalid",
                };
                (reason, error)
            })?;
            let text = self.book.text(&release, key, channel, &language);
            let names = text.as_deref().and_then(content::names).unwrap_or_default();
            for value in wish.values {
                if names.contains(&value.name.as_str()) && !values.contains(value) {
                    values.push(value.clone());
                }
            }
        }
        Ok(Draft {
            language,
            release,
            values,
            steps,
            untranslated,
            fact: (
                crate::gate::standing(reach.standing),
                reach.sms,
                reach.email,
            ),
            quiet: crate::gate::quiet_wait(
                rule.topic,
                &reach,
                timing.quiet,
                self.clock.now().unix_millis(),
            ),
            switched_off: chosen_off && !rule.steps.is_empty(),
            previous: (
                rule.also_previous && reach.previous_sms,
                rule.also_previous && reach.previous_email,
            ),
        })
    }

    async fn store(
        &self,
        tx: &mut Tx<'_>,
        rule: &Rule,
        wish: &Wish<'_>,
        draft: &Draft,
    ) -> Result<MessageId, Fault> {
        let (party, key) = (row_of_party(wish.party), rule.template_key.as_str());
        let new = MessageId::new(&*self.clock, &*self.random);
        let id = RowId::new(new.to_bytes());
        let sealed = self.keys.seal(id, &draft.values)?;
        let params = (
            id,
            &*wish.origin,
            &*wish.content,
            party,
            key,
            wish.subject,
            rule.topic.code(),
            rule.category.code(),
            rule.closure,
            draft.language.as_str(),
            &*draft.release,
            &*sealed,
            wish.happened,
            seconds(self.book.timing().expiry(rule.topic)),
            wish.campaign.map(|(campaign, _)| campaign),
        );
        if tx.run::<InsertMessage>(params).await? == 0 {
            return self.same(tx, wish, party, key).await;
        }
        self.plan_deliveries(tx, id, rule, draft).await?;
        // At most ten.
        for (number, (reference, facts)) in (1_i32..).zip(wish.documents) {
            let hash = unhex(&facts.hash).ok_or(Fault::Damaged("hash"))?;
            let params = (
                id,
                number,
                reference.as_str(),
                &hash[..],
                At(facts.valid_from),
                facts.valid_until.map(At),
            );
            tx.run::<InsertDocument>(params).await?;
        }
        let (standing, sms, email) = draft.fact;
        tx.run::<PutFact>((party, standing, sms, email)).await?;
        if let Some(missing) = &draft.untranslated {
            let what = format!("{key}:{}", missing.as_str());
            alert(tx, "translation", &what, "translation_missing").await?;
        }
        tx.run::<QueueMessage>((id,)).await?;
        if draft.steps.is_empty() {
            let reachable = rule.steps.is_empty() || draft.switched_off;
            if reachable {
                tx.optional::<Settle>((id,)).await?;
            } else {
                self.unreachable(tx, id, new).await?;
            }
        }
        Ok(new)
    }

    async fn plan_deliveries(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
        rule: &Rule,
        draft: &Draft,
    ) -> Result<(), Fault> {
        let expiry = self.book.timing().expiry(rule.topic);
        for (step, wait) in &draft.steps {
            let wait = draft.quiet.saturating_add(*wait);
            let channel = step.channel;
            let both = match channel {
                MessageChannel::Sms => draft.previous.0,
                MessageChannel::Email => draft.previous.1,
                _ => false,
            };
            for number in 1..=1_i32.saturating_add(i32::from(both)) {
                let params = (
                    id,
                    channel.code(),
                    step.after_push,
                    seconds(wait),
                    seconds(expiry.saturating_add(draft.quiet)),
                    number,
                );
                tx.run::<InsertDelivery>(params).await?;
            }
        }
        Ok(())
    }

    /// No outside channel can reach this person: the inbox copy stays, delivery failed.
    async fn unreachable(&self, tx: &mut Tx<'_>, id: RowId, new: MessageId) -> Result<(), Fault> {
        tx.run::<FailMessage>((id,)).await?;
        crate::tell::failed(tx, new, "no_channel").await
    }

    /// The message that is there already for this origin, person and key.
    async fn same(
        &self,
        tx: &mut Tx<'_>,
        wish: &Wish<'_>,
        party: RowId,
        key: &str,
    ) -> Result<MessageId, Fault> {
        let found = tx
            .optional::<FindMessage>((&wish.origin, party, key))
            .await?;
        let (id, content) = found.ok_or(Fault::Damaged("message"))?;
        if content != wish.content {
            return Err(Fault::General(GeneralError::KeyReused));
        }
        MessageId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("id"))
    }

    async fn withhold(
        &self,
        tx: &mut Tx<'_>,
        rule: &Rule,
        wish: &Wish<'_>,
        reason: &'static str,
    ) -> Result<(), Fault> {
        let key: &Code = &rule.template_key;
        let params = (
            &*wish.origin,
            row_of_party(wish.party),
            key.as_str(),
            reason,
        );
        tx.run::<InsertWithheld>(params).await?;
        if matches!(
            reason,
            "template_unknown" | "placeholder_invalid" | "party_unknown" | "unsafe_text"
        ) {
            let entry = format!("{}:{}:{}", wish.origin, wish.party, key.as_str());
            let reason = match reason {
                "template_unknown" => Reason::new("template_unknown"),
                "placeholder_invalid" => Reason::new("placeholder_invalid"),
                "unsafe_text" => Reason::new("unsafe_text"),
                _ => Reason::new("party_unknown"),
            };
            let what = key.write().to_string();
            kit_jobs::report(tx, Storage, &WITHHELD, entry, what.as_bytes(), reason).await?;
        }
        Ok(())
    }
}
