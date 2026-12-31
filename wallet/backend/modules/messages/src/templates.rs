// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check of a text pack before its release is approved, and the preview and test of a
//! text by staff.

use kit_contract::{Admitted, Language, PersonalText};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_money::Money;

use crate::content::{self, Filled};
use crate::fault::Fault;
use crate::ports::{Answer, Kind, Parcel, Rule};
use crate::texts::Order;
use crate::words;
use crate::{
    MessageChannel, MessageDeliveryState, MessageError, MessageModule, MessageTopic,
    PreviewTemplateRequest, PreviewTemplateResponse, TestTemplateRequest, TestTemplateResponse, op,
};

/// Something that the check of a text pack found.
#[derive(Clone, Debug)]
pub struct Finding {
    /// The key of the text.
    pub template_key: String,
    /// The channel.
    pub channel: MessageChannel,
    /// The language.
    pub language: String,
    /// Why the release must be refused; nothing for a warning.
    pub fault: Option<MessageError>,
    /// The SMS parts with the longest values, else zero.
    pub parts: u32,
    /// What they cost, if the price is known.
    pub cost: Option<Money>,
}

/// The longest value of a kind.
fn longest(name: &str, kind: Kind) -> Filled {
    let text = match kind {
        Kind::Money => "XXX 999999999999999.99".to_owned(),
        Kind::Date => "31/12/2026".to_owned(),
        // A card without known digits takes the neutral word instead.
        Kind::MaskedAccount if name == "card" => "x".repeat(crate::cards::LONGEST_WORD),
        Kind::MaskedAccount => "********9999".to_owned(),
        Kind::PartyName | Kind::Text => "x".repeat(100),
    };
    Filled {
        name: name.to_owned(),
        kind,
        text,
        own: true,
    }
}

/// The channels for which a rule needs a text.
fn needed(rule: &Rule) -> Vec<MessageChannel> {
    let mut channels = vec![MessageChannel::Inbox];
    channels.extend(rule.steps.iter().map(|step| step.channel));
    let serious = matches!(rule.topic, MessageTopic::Security | MessageTopic::Money);
    if (serious || rule.critical)
        && channels.contains(&MessageChannel::Push)
        && !channels.contains(&MessageChannel::Sms)
    {
        channels.push(MessageChannel::Sms);
    }
    channels
}

impl MessageModule {
    /// Checks every text of the rules in force in a release. The first language of the
    /// institution must have each of them; an empty list of faults lets the release pass.
    #[must_use]
    pub fn check_texts(&self, release: &str, languages: &[Language]) -> Vec<Finding> {
        let first = self.book.default_language();
        let mut found = Vec::new();
        for rule in self.book.all_rules() {
            for channel in needed(&rule) {
                for language in languages.iter().chain([&first]) {
                    let key = rule.template_key.as_str();
                    let text = self.book.text(release, key, channel, language);
                    let finding = match text {
                        Some(text) => self.check_text(&rule, release, channel, language, &text),
                        None if *language == first => Some(Finding {
                            template_key: key.to_owned(),
                            channel,
                            language: language.as_str().to_owned(),
                            fault: Some(MessageError::TemplateUnknown),
                            parts: 0,
                            cost: None,
                        }),
                        None => None,
                    };
                    found.extend(finding);
                }
            }
        }
        found
    }

    fn check_text(
        &self,
        rule: &Rule,
        release: &str,
        channel: MessageChannel,
        language: &Language,
        template: &str,
    ) -> Option<Finding> {
        let finding = |fault, parts: u32| {
            let timing = self.book.timing();
            let price = timing.sms_part_cost.filter(|_| parts > 0);
            Some(Finding {
                template_key: rule.template_key.as_str().to_owned(),
                channel,
                language: language.as_str().to_owned(),
                fault,
                parts,
                cost: price.and_then(|price| price.checked_mul(i64::from(parts)).ok()),
            })
        };
        let safe = self.guard(release, language).is_some_and(|guard| {
            let bare = words::without_places(template);
            guard.allows(channel, template) && guard.allows(channel, &bare)
        });
        if !safe {
            return finding(Some(MessageError::UnsafeText), 0);
        }
        let Some(names) = content::names(template) else {
            return finding(Some(MessageError::PlaceholderInvalid), 0);
        };
        if !self.card_covered(rule, release, language, template) {
            return finding(Some(MessageError::TemplateUnknown), 0);
        }
        let code = names.contains(&"code");
        let mut filled = Vec::new();
        for name in &names {
            let kind = match *name {
                "code" | "institution" => Some(Kind::Text),
                name => content::kind_of(rule, name),
            };
            let value = kind.map(|kind| longest(name, kind));
            let shown =
                value.filter(|v| *name == "institution" || content::may_show(channel, v, false));
            match shown {
                Some(value) => filled.push(value),
                None => return finding(Some(MessageError::PlaceholderInvalid), 0),
            }
        }
        let sms = channel == MessageChannel::Sms;
        let reference = rule.topic == MessageTopic::Money && !names.contains(&"reference");
        if sms && (reference || (code && !names.contains(&"purpose"))) {
            return finding(Some(MessageError::PlaceholderInvalid), 0);
        }
        if !sms {
            return None;
        }
        let Some(text) = content::render(template, channel, &filled, false) else {
            return finding(Some(MessageError::PlaceholderInvalid), 0);
        };
        let parts = content::sms_parts(&format!("{}: {text}", self.book.institution()));
        if parts > self.book.timing().max_sms_parts {
            finding(Some(MessageError::PlaceholderInvalid), parts)
        } else if parts > 1 {
            finding(None, parts)
        } else {
            None
        }
    }

    async fn sample(&self, request: &PreviewTemplateRequest) -> Result<String, Fault> {
        let rule = self
            .book
            .rule_of(request.template_key.as_str())
            .ok_or(MessageError::TemplateUnknown)?;
        let release = request.release.to_string();
        let order = Order {
            rule: &rule,
            release: &release,
            language: &request.language,
            channel: request.channel,
            values: &request.values,
            own: request.values.iter().find_map(|v| v.party_id),
            detail: false,
            code: None,
        };
        Ok(self.compose(&order).await?)
    }

    pub(crate) async fn preview(
        &self,
        request: &PreviewTemplateRequest,
    ) -> Result<PreviewTemplateResponse, Fault> {
        let text = self.sample(request).await?;
        let sms = request.channel == MessageChannel::Sms;
        let parts = sms.then(|| content::sms_parts(&text));
        let price = self.book.timing().sms_part_cost;
        let cost = parts.zip(price);
        Ok(PreviewTemplateResponse {
            text: PersonalText::new(text),
            parts,
            cost: cost.and_then(|(n, price)| price.checked_mul(i64::from(n)).ok()),
        })
    }

    pub(crate) async fn test(
        &self,
        admitted: &Admitted<op::TestTemplate>,
        request: &TestTemplateRequest,
    ) -> Result<TestTemplateResponse, Fault> {
        let invalid = |field| Fault::General(GeneralError::InvalidRequest { field });
        let key = admitted.key().ok_or_else(|| invalid("key"))?;
        if !matches!(request.channel, MessageChannel::Sms | MessageChannel::Voice) {
            return Err(invalid("channel"));
        }
        if self.people.staff_phone(&request.number).await != Some(true) {
            return Err(MessageError::TestRecipientNotStaff.into());
        }
        let preview = PreviewTemplateRequest {
            template_key: request.template_key.clone(),
            channel: request.channel,
            language: request.language.clone(),
            release: request.release.clone(),
            values: request.values.clone(),
        };
        let text = self.sample(&preview).await?;
        let provider = self.of(request.channel).into_iter().next();
        let provider = provider.ok_or(MessageError::DeliveryUnavailable)?;
        let parcel = Parcel {
            key: format!("message.TestTemplate:{key}"),
            party: None,
            number: Some(request.number.clone()),
            text: PersonalText::new(text),
            again: false,
            push_token: None,
            previous: false,
            cash: false,
            code: false,
            until: self.within(MessageTopic::Service),
        };
        let boundary = Boundary::new("message.Test", "send", Moment::BeforeSending);
        self.boundaries.step_boundary(boundary);
        let state = match self.bounded(provider.send(&parcel)).await {
            Answer::Accepted(_) => MessageDeliveryState::HandedOver,
            _ => MessageDeliveryState::Failed,
        };
        Ok(TestTemplateResponse { state })
    }

    /// Asks every email provider for the records of its domain (`MSG-025`), stores the answer
    /// and reports a failed or unknown one to staff.
    ///
    /// # Errors
    /// A database error.
    pub async fn check_domains(
        &self,
        ctx: &mut kit_db::Context,
    ) -> Result<(), kit_contract::Refusal<MessageError>> {
        for provider in self.of(MessageChannel::Email) {
            let passed = provider.domain_authenticated().await == Some(true);
            let name = provider.name().to_owned();
            let boundary = Boundary::new("message.CheckDomains", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            ctx.transaction_boxed(kit_db::Cause::operation("message.Send"), |tx| {
                let name = &name;
                Box::pin(async move {
                    tx.run::<crate::queries::NoteDomain>((name, passed)).await?;
                    if !passed {
                        crate::intake::alert(tx, "domain", name, "domain_not_authenticated")
                            .await?;
                    }
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }
}
