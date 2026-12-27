// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rules and texts of `messages` from a signed release file: the one document
//! `message_rules` of it. Without the file there is no rule, so nothing is sent.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use configuration::sign::KeyList;
use kit_contract::{Code, Language};
use messages::{
    Book, Choice, Kind, MessageCategory, MessageChannel, MessageTopic, Rule, Step, Timing, Words,
};
use serde_json::Value as Json;

use crate::signed;

/// What the release says; empty without a file.
pub(crate) struct Released {
    digest: String,
    institution: String,
    language: Language,
    rules: Vec<Rule>,
    texts: BTreeMap<(String, String), String>,
    words: BTreeMap<String, Words>,
}

fn text(value: &Json, name: &str) -> Option<String> {
    value.get(name)?.as_str().map(str::to_owned)
}

fn texts_of(value: &Json, name: &str) -> Option<Vec<String>> {
    let list = value.get(name)?.as_array()?.iter();
    list.map(|one| one.as_str().map(str::to_owned)).collect()
}

/// A rule of a one-time code: security, by SMS, from the modules that it names.
fn rule(said: &Json) -> Option<Rule> {
    let plain = |name: &str| (name.to_owned(), Kind::Text);
    Some(Rule {
        template_key: Code::parse(&text(said, "template_key")?).ok()?,
        to: String::new(),
        senders: texts_of(said, "senders")?,
        topic: MessageTopic::Security,
        category: MessageCategory::Security,
        steps: vec![Step {
            channel: MessageChannel::Sms,
            after_push: false,
        }],
        critical: false,
        closure: false,
        placeholders: vec![plain("code"), plain("purpose"), plain("institution")],
        choice: Choice::Fixed,
        cash: false,
        also_previous: false,
    })
}

impl Released {
    pub(crate) fn none() -> Option<Self> {
        Some(Self {
            digest: String::new(),
            institution: String::new(),
            language: Language::parse("en").ok()?,
            rules: Vec::new(),
            texts: BTreeMap::new(),
            words: BTreeMap::new(),
        })
    }

    /// The release in this file; nothing if a signature is missing or foreign, or if it does
    /// not hold exactly one `message_rules` document that can be read as a whole.
    pub(crate) fn load(file: &Path, trust: &KeyList) -> Option<Self> {
        let proven = signed::load(file, trust)?;
        let mut found = proven.members.iter().filter(|m| m.kind == "message_rules");
        let (Some(member), None) = (found.next(), found.next()) else {
            return None;
        };
        let document = configuration::json::parse(&member.content)?;
        let language = text(&document, "default_language")?;
        let rules = document.get("rules")?.as_array()?.iter().map(rule);
        let (mut texts, mut words) = (BTreeMap::new(), BTreeMap::new());
        for (of, said) in document.get("texts")?.as_object()? {
            for (key, template) in said.as_object()? {
                let key = key.strip_prefix("message.")?.to_owned();
                texts.insert((of.clone(), key), template.as_str()?.to_owned());
            }
        }
        for (of, said) in document.get("words")?.as_object()? {
            let of_language = Words {
                secrets: texts_of(said, "secrets")?,
                asks: texts_of(said, "asks")?,
                negations: texts_of(said, "negations")?,
            };
            words.insert(of.clone(), of_language);
        }
        Some(Self {
            digest: proven.content.release,
            institution: text(&document, "institution")?,
            language: Language::parse(&language).ok()?,
            rules: rules.collect::<Option<_>>()?,
            texts,
            words,
        })
    }
}

/// The defaults of messages.md for what a code needs; every other limit is zero.
impl Book for Released {
    fn rules(&self, _: &str) -> Vec<Rule> {
        Vec::new()
    }
    fn rule_of(&self, template_key: &str) -> Option<Rule> {
        let mut rules = self.rules.iter();
        rules
            .find(|rule| rule.template_key.as_str() == template_key)
            .cloned()
    }
    fn release(&self) -> String {
        self.digest.clone()
    }
    fn all_rules(&self) -> Vec<Rule> {
        self.rules.clone()
    }
    fn institution(&self) -> String {
        self.institution.clone()
    }
    fn default_language(&self) -> Language {
        self.language.clone()
    }
    fn text(
        &self,
        release: &str,
        key: &str,
        channel: MessageChannel,
        language: &Language,
    ) -> Option<String> {
        if release != self.digest || channel != MessageChannel::Sms {
            return None;
        }
        let of = |language: &str| {
            let key = (language.to_owned(), format!("{key}.sms"));
            self.texts.get(&key).cloned()
        };
        of(language.as_str()).or_else(|| of(self.language.as_str()))
    }
    fn words(&self, release: &str, language: &Language) -> Option<Words> {
        (release == self.digest)
            .then(|| self.words.get(language.as_str()))
            .flatten()
            .cloned()
    }
    fn timing(&self) -> Timing {
        let sends = !self.rules.is_empty();
        let when = |time: Duration| if sends { time } else { Duration::ZERO };
        let of = |number: u32| if sends { number } else { 0 };
        Timing {
            push_wait: Duration::ZERO,
            expiry_security: when(Duration::from_hours(1)),
            expiry_money: Duration::ZERO,
            expiry_service: Duration::ZERO,
            expiry_offers: Duration::ZERO,
            resend_limit: 0,
            codes_short: of(3),
            codes_day: of(8),
            provider_timeout: when(Duration::from_secs(4)),
            retry_pause: Duration::ZERO,
            tries: of(1),
            max_sms_parts: of(3),
            sms_part_cost: None,
            sms_budget: None,
            offers_per_day: 0,
            quiet: (0, 0),
            bulk_rate: 0,
            bulk_fail_percent: 0,
            email_code_tries: 0,
            email_code_lifetime: Duration::ZERO,
            push_failures: 0,
            retention: None,
        }
    }
}
