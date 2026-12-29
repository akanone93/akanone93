// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The card in a message. No event holds its digits: the module asks for them once for each
//! event, and they stand in the message only. Where nothing is answered in time, the neutral
//! word of the text pack takes their place.

use core::time::Duration;

use kit_contract::{Language, PersonalText};
use kit_ids::CardId;

use crate::content::{self, harmless};
use crate::ports::{Kind, Rule};
use crate::{MessageChannel, MessageModule, MessageValue};

/// The placeholder of a rule that stands for the card, of the type masked account.
const PLACE: &str = "card";
/// The text of the pack that names a card whose digits are not known.
const WORD: &str = "card_word";
/// The longest such word, so that the length of an SMS can be checked before its release.
pub(crate) const LONGEST_WORD: usize = 20;
/// How long an event waits for the digits; the rest of the time of `MSG-013` stays.
const WAIT: Duration = Duration::from_secs(1);

/// Whether the rule has a place for a card.
pub(crate) fn names_card(rule: &Rule) -> bool {
    let mut all = rule.placeholders.iter();
    all.any(|(name, kind)| name == PLACE && *kind == Kind::MaskedAccount)
}

/// Whether the place of this name holds a card for which no digits are known.
pub(crate) fn unanswered(name: &str, values: &[MessageValue]) -> bool {
    let mut found = values.iter().filter(|value| value.name.as_str() == name);
    let (Some(value), None) = (found.next(), found.next()) else {
        return false;
    };
    let empty = value.money.is_none() && value.date.is_none() && value.text.is_none();
    name == PLACE && empty && value.masked_account.is_none() && value.party_id.is_none()
}

/// Exactly four digits behind four dots; nothing for every other answer.
fn masked(digits: &PersonalText) -> Option<PersonalText> {
    let digits = crate::seal::text(digits);
    let four = digits.len() == 4 && digits.bytes().all(|b| b.is_ascii_digit());
    four.then(|| PersonalText::new(format!("•••• {digits}")))
}

/// The values of an event for one rule. What the sender says of the card does not count.
pub(crate) fn with_card(
    rule: &Rule,
    given: &[MessageValue],
    card: Option<&PersonalText>,
) -> Vec<MessageValue> {
    let mut values = given.to_vec();
    if !names_card(rule) {
        return values;
    }
    values.retain(|value| value.name.as_str() != PLACE);
    // The name is a code by its form, so this never fails; without it the text is refused.
    if let Ok(name) = kit_contract::Code::parse(PLACE) {
        values.push(MessageValue {
            name,
            money: None,
            date: None,
            masked_account: card.cloned(),
            party_id: None,
            text: None,
        });
    }
    values
}

impl MessageModule {
    /// The digits of the card of an event, if a rule needs them and they come in time.
    pub(crate) async fn card_of(
        &self,
        rules: &[Rule],
        card: Option<CardId>,
    ) -> Option<PersonalText> {
        let (cards, card) = (self.cards.as_ref()?, card?);
        if !rules.iter().any(names_card) {
            return None;
        }
        let answer = tokio::time::timeout(WAIT, cards.last_four(card)).await;
        masked(&answer.ok()??)
    }

    /// The neutral word for a card in a release; nothing where there is none that can be shown.
    pub(crate) fn card_word(&self, release: &str, language: &Language) -> Option<String> {
        let inbox = MessageChannel::Inbox;
        let word = self.book.text(release, WORD, inbox, language)?;
        let guard = self.guard(release, language)?;
        let fits = word.chars().count() <= LONGEST_WORD && harmless(&word);
        (fits && guard.allows(inbox, &word)).then_some(word)
    }

    /// Whether this text of the rule can be written, also when the card is not known.
    pub(crate) fn card_covered(
        &self,
        rule: &Rule,
        release: &str,
        language: &Language,
        template: &str,
    ) -> bool {
        let names = content::names(template).unwrap_or_default();
        let card = names_card(rule) && names.contains(&PLACE);
        !card || self.card_word(release, language).is_some()
    }
}
