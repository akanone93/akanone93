// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One text of one channel, ready to go out: the template of the release, its values, and what
//! the module itself adds.

use kit_contract::Language;

use crate::cards;
use crate::content::{self, Filled};
use crate::ports::{Kind, Rule};
use crate::words::{self, Guard};
use crate::{MessageChannel, MessageError, MessageModule, MessageValue};

/// What a text is written from.
pub(crate) struct Order<'a> {
    pub(crate) rule: &'a Rule,
    pub(crate) release: &'a str,
    pub(crate) language: &'a Language,
    pub(crate) channel: MessageChannel,
    pub(crate) values: &'a [MessageValue],
    /// The person whose name an email may hold.
    pub(crate) own: Option<kit_ids::PartyId>,
    /// The person lets amounts stand on the locked screen.
    pub(crate) detail: bool,
    /// The one-time code of a text that hands one over.
    pub(crate) code: Option<&'a str>,
}

impl MessageModule {
    /// The template of the channel; a push with details has its own, if the pack has one.
    fn template(&self, order: &Order<'_>) -> Option<String> {
        let key = order.rule.template_key.as_str();
        let (release, channel, language) = (order.release, order.channel, order.language);
        if channel == MessageChannel::Push && order.detail {
            let detailed = format!("{key}.detail");
            if let Some(text) = self.book.text(release, &detailed, channel, language) {
                return Some(text);
            }
        }
        self.book.text(release, key, channel, language)
    }

    /// The words that guard a language in a release.
    pub(crate) fn guard(&self, release: &str, language: &Language) -> Option<Guard> {
        Guard::of(&self.book.words(release, language)?)
    }

    /// A sentence that the module adds to every text of one kind.
    fn added(&self, order: &Order<'_>, key: &str) -> Result<String, MessageError> {
        let text = self
            .book
            .text(order.release, key, order.channel, order.language)
            .ok_or(MessageError::TemplateUnknown)?;
        let guard = self.guard(order.release, order.language);
        if guard.is_some_and(|g| g.allows(order.channel, &text)) && !text.contains(['{', '}']) {
            Ok(text)
        } else {
            Err(MessageError::UnsafeText)
        }
    }

    /// The finished text. An SMS names the institution, an SMS with a code warns not to give
    /// it away, and an email says to open the app.
    pub(crate) async fn compose(&self, order: &Order<'_>) -> Result<String, MessageError> {
        let template = self.template(order).ok_or(MessageError::TemplateUnknown)?;
        let guard = self.guard(order.release, order.language);
        let guard = guard.ok_or(MessageError::UnsafeText)?;
        let bare = words::without_places(&template);
        if !guard.allows(order.channel, &template) || !guard.allows(order.channel, &bare) {
            return Err(MessageError::UnsafeText);
        }
        let names = content::names(&template).ok_or(MessageError::PlaceholderInvalid)?;
        let code_text = order.code.is_some() && order.channel == MessageChannel::Sms;
        if code_text && !(names.contains(&"code") && names.contains(&"purpose")) {
            return Err(MessageError::PlaceholderInvalid);
        }
        let institution = self.book.institution();
        let mut filled = Vec::new();
        for name in names {
            let value = match (name, order.code) {
                ("code", Some(code)) => Some(plain("code", code)),
                ("institution", _) => Some(plain("institution", &institution)),
                // What a code is for is a word of the release, where it has one.
                ("purpose", Some(_)) => self.purpose(order).await,
                _ => self.fill(order, name).await,
            };
            filled.push(value.ok_or(MessageError::PlaceholderInvalid)?);
        }
        let mut text = content::render(&template, order.channel, &filled, order.detail)
            .ok_or(MessageError::PlaceholderInvalid)?;
        match order.channel {
            MessageChannel::Sms | MessageChannel::Voice => {
                if !text.contains(&institution) {
                    text = format!("{institution}: {text}");
                }
                if code_text {
                    text = format!("{text} {}", self.added(order, "code_warning")?);
                }
            }
            MessageChannel::Email => {
                text = format!("{text}\n{}", self.added(order, "open_app")?);
            }
            _ => {}
        }
        // Values can spell what the template does not say.
        if !guard.allows(order.channel, &text) {
            return Err(MessageError::UnsafeText);
        }
        Ok(text)
    }

    /// The text `purpose_<value>` of the release, else the value itself.
    async fn purpose(&self, order: &Order<'_>) -> Option<Filled> {
        let given = self.fill(order, "purpose").await?;
        let key = format!("purpose_{}", given.text);
        let (release, channel) = (order.release, order.channel);
        let word = self.book.text(release, &key, channel, order.language);
        Some(match word {
            Some(text) => Filled { text, ..given },
            None => given,
        })
    }

    /// The value of one place of the rule.
    async fn fill(&self, order: &Order<'_>, name: &str) -> Option<Filled> {
        let kind = content::kind_of(order.rule, name)?;
        let mut party = None;
        let mut own = false;
        if kind == Kind::PartyName {
            let value = order.values.iter().find(|v| v.name.as_str() == name)?;
            let named = value.party_id?;
            own = order.own == Some(named);
            party = self.people.name(named, order.language).await;
        }
        if kind == Kind::MaskedAccount && cards::unanswered(name, order.values) {
            let word = self.card_word(order.release, order.language)?;
            return Some(Filled {
                kind,
                ..plain(name, &word)
            });
        }
        let language = order.language.as_str();
        let filled = content::filled(name, kind, order.values, party.as_deref(), language)?;
        Some(Filled { own, ..filled })
    }
}

fn plain(name: &str, text: &str) -> Filled {
    Filled {
        name: name.to_owned(),
        kind: Kind::Text,
        text: text.to_owned(),
        own: false,
    }
}
