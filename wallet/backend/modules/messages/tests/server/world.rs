// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template, with rules, texts and persons
//! of the test.

use core::time::Duration;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use kit_contract::{Code, Language};
use kit_db::Context;
use kit_ids::{FixedClock, Instant, PartyId, SeededRandom};
use kit_testdb::TestDb;
use messages::{
    Book, Keys, Kind, MessageCategory, MessageChannel, MessageModule, MessageTopic, People, Reach,
    Rule, Standing, Step, Timing, Waiting,
};

pub(crate) struct Texts {
    pub(crate) rules: Mutex<Vec<(String, Rule)>>,
    pub(crate) texts: Mutex<BTreeMap<(String, &'static str, String), String>>,
}

pub(crate) fn rule(key: &str, topic: MessageTopic, channels: &[MessageChannel]) -> Rule {
    Rule {
        template_key: Code::parse(key).unwrap(),
        to: "owner".into(),
        senders: vec!["identity".into()],
        topic,
        category: MessageCategory::Payment,
        steps: channels
            .iter()
            .map(|channel| Step {
                channel: *channel,
                after_push: false,
            })
            .collect(),
        critical: false,
        closure: false,
        placeholders: vec![
            ("money".into(), Kind::Money),
            ("account".into(), Kind::MaskedAccount),
            ("who".into(), Kind::PartyName),
            ("reference".into(), Kind::Text),
            ("note".into(), Kind::Text),
        ],
    }
}

impl Texts {
    /// A rule of an event with a text for the inbox and each channel.
    pub(crate) fn add(&self, event: &str, rule: Rule) {
        for step in &rule.steps {
            let text = match step.channel {
                MessageChannel::Push => "You have news.",
                _ => "Note {note}. Ref {reference}",
            };
            if step.channel == MessageChannel::Push {
                let sms = "Note {note}. Ref {reference}";
                self.text_of(rule.template_key.as_str(), MessageChannel::Sms, "en", sms);
            }
            self.text_of(rule.template_key.as_str(), step.channel, "en", text);
        }
        self.text_of(
            rule.template_key.as_str(),
            MessageChannel::Inbox,
            "en",
            "{note}",
        );
        self.rules.lock().unwrap().push((event.into(), rule));
    }

    pub(crate) fn text_of(&self, key: &str, channel: MessageChannel, language: &str, text: &str) {
        let at = (key.to_owned(), channel.code(), language.to_owned());
        self.texts.lock().unwrap().insert(at, text.into());
    }
}

impl Book for Texts {
    fn rules(&self, event: &str) -> Vec<Rule> {
        let rules = self.rules.lock().unwrap();
        let of = rules.iter().filter(|(name, _)| name == event);
        of.map(|(_, rule)| rule.clone()).collect()
    }

    fn rule_of(&self, key: &str) -> Option<Rule> {
        let rules = self.rules.lock().unwrap();
        let found = rules.iter().find(|(_, r)| r.template_key.as_str() == key);
        found.map(|(_, rule)| rule.clone())
    }

    fn release(&self) -> String {
        "release-1".into()
    }

    fn default_language(&self) -> Language {
        Language::parse("en").unwrap()
    }

    fn text(
        &self,
        _: &str,
        key: &str,
        channel: MessageChannel,
        language: &Language,
    ) -> Option<String> {
        let at = (key.to_owned(), channel.code(), language.as_str().to_owned());
        self.texts.lock().unwrap().get(&at).cloned()
    }

    fn timing(&self) -> Timing {
        let hour = Duration::from_secs(3600);
        Timing {
            push_wait: Duration::from_secs(60),
            expiry_security: hour,
            expiry_money: hour,
            expiry_service: hour,
            expiry_offers: hour,
            resend_limit: 2,
            provider_timeout: Duration::from_millis(200),
            retry_pause: Duration::from_secs(5),
            tries: 2,
        }
    }
}

#[derive(Default)]
pub(crate) struct Persons(pub(crate) Mutex<BTreeMap<PartyId, Reach>>);

impl People for Persons {
    fn reach(&self, party: PartyId) -> Waiting<'_, Option<Reach>> {
        let found = self.0.lock().unwrap().get(&party).cloned();
        Box::pin(async move { found })
    }

    fn name<'a>(&'a self, _: PartyId, _: &'a Language) -> Waiting<'a, Option<String>> {
        Box::pin(async { Some("A. Person".to_owned()) })
    }
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) book: Arc<Texts>,
    pub(crate) people: Arc<Persons>,
    pub(crate) module: Arc<MessageModule>,
    clock: Arc<FixedClock>,
    random: Arc<SeededRandom>,
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(messages::MIGRATIONS).await;
        let book = Arc::new(Texts {
            rules: Mutex::default(),
            texts: Mutex::default(),
        });
        let people = Arc::new(Persons::default());
        let start = Instant::from_unix_millis(1_800_000_000_000).unwrap();
        let clock = Arc::new(FixedClock::new(start));
        let random = Arc::new(SeededRandom::new(1));
        let module = Arc::new(MessageModule::new(
            book.clone(),
            people.clone(),
            Keys::new(&[1; 32], &[2; 32]).unwrap(),
            clock.clone(),
            random.clone(),
        ));
        Self {
            db,
            book,
            people,
            module,
            clock,
            random,
        }
    }

    /// A customer with a push address and a phone number.
    pub(crate) fn person(&self) -> PartyId {
        let party = PartyId::new(&*self.clock, &*self.random);
        let reach = Reach {
            standing: Standing::Active,
            language: Language::parse("en").unwrap(),
            push: true,
            sms: true,
            email: false,
            marketing: false,
        };
        self.people.0.lock().unwrap().insert(party, reach);
        party
    }

    pub(crate) fn change(&self, party: PartyId, change: impl FnOnce(&mut Reach)) {
        change(self.people.0.lock().unwrap().get_mut(&party).unwrap());
    }

    pub(crate) fn count(&self, what: &str) -> String {
        self.db.ask(&format!("SELECT count(*) FROM message.{what}"))
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("message", "stf_1")
    }
}
