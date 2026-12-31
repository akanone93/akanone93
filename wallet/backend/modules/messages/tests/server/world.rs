// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template, with rules, texts and persons
//! of the test.

use core::time::Duration;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use kit_contract::{Code, Hash, Language, PersonalText, WebAddress};
use kit_db::Context;
use kit_ids::{CardId, DeviceId, FixedClock, Instant, PartyId, SeededRandom};
use kit_money::{Currency, Money};
use kit_testdb::TestDb;
use messages::{
    Answer, Audience, Book, Cards, Choice, Documents, FileFacts, Keys, Kind, MessageCategory,
    MessageChannel, MessageModule, MessageTopic, Parcel, People, Provider, Reach, Rule, Silent,
    Standing, Step, Timing, Waiting, Words,
};

pub(crate) struct Texts {
    pub(crate) rules: Mutex<Vec<(String, Rule)>>,
    pub(crate) stored: Mutex<BTreeMap<(String, &'static str, String), String>>,
    pub(crate) expiry: Mutex<Option<Duration>>,
    pub(crate) budget: Mutex<Option<Money>>,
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
        choice: Choice::Any,
        cash: false,
        also_previous: false,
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
        self.stored.lock().unwrap().insert(at, text.into());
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

    fn all_rules(&self) -> Vec<Rule> {
        let rules = self.rules.lock().unwrap();
        rules.iter().map(|(_, rule)| rule.clone()).collect()
    }

    fn institution(&self) -> String {
        "The Institution".into()
    }

    fn release(&self) -> String {
        "a".repeat(64)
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
        let added = match key {
            "code_warning" => Some("Never give this code to anybody."),
            "open_app" => Some("Open the app to read it."),
            _ => None,
        };
        let stored = self.stored.lock().unwrap().get(&at).cloned();
        stored.or_else(|| added.map(str::to_owned))
    }

    fn words(&self, _: &str, language: &Language) -> Option<Words> {
        let list = |words: &[&str]| words.iter().map(|w| (*w).to_owned()).collect();
        let (secrets, asks, negations): (&[&str], &[&str], &[&str]) = match language.as_str() {
            "en" => (
                &["pin", "password", "code"],
                &["send", "reply", "tell"],
                &["never"],
            ),
            "de" => (&["kennwort", "geheimzahl"], &["sende", "schick"], &["nie"]),
            "fr" => (
                &["code secret", "mot de passe"],
                &["envoyez", "donnez"],
                &["jamais"],
            ),
            "ru" => (
                &["пароль", "пинкод"],
                &["отправьте", "сообщите"],
                &["никогда"],
            ),
            "zh" => (&["密码", "验证码"], &["发送", "告诉"], &["请勿", "不要"]),
            _ => return None,
        };
        Some(Words {
            secrets: list(secrets),
            asks: list(asks),
            negations: list(negations),
        })
    }

    fn timing(&self) -> Timing {
        let hour = Duration::from_secs(3600);
        Timing {
            push_wait: Duration::from_secs(60),
            expiry_security: hour,
            expiry_money: self.expiry.lock().unwrap().unwrap_or(hour),
            codes_short: 3,
            codes_day: 8,
            expiry_service: hour,
            expiry_offers: hour,
            resend_limit: 2,
            provider_timeout: Duration::from_millis(200),
            retry_pause: Duration::from_secs(5),
            tries: 2,
            max_sms_parts: 3,
            sms_part_cost: Some(Money::new(Currency::parse("XAF").unwrap(), 20)),
            sms_budget: *self.budget.lock().unwrap(),
            offers_per_day: 2,
            quiet: (21 * 60, 8 * 60),
            bulk_rate: 20,
            bulk_fail_percent: 20,
            email_code_tries: 5,
            email_code_lifetime: Duration::from_mins(30),
            push_failures: 3,
            retention: None,
        }
    }
}

#[derive(Default)]
pub(crate) struct Persons(
    pub(crate) Mutex<BTreeMap<PartyId, Reach>>,
    /// Nobody answers.
    pub(crate) std::sync::atomic::AtomicBool,
);

impl People for Persons {
    fn reach(&self, party: PartyId) -> Waiting<'_, Result<Option<Reach>, Silent>> {
        let found = self.0.lock().unwrap().get(&party).cloned();
        let silent = self.1.load(std::sync::atomic::Ordering::SeqCst);
        Box::pin(async move { if silent { Err(Silent) } else { Ok(found) } })
    }

    fn name<'a>(&'a self, _: PartyId, _: &'a Language) -> Waiting<'a, Option<String>> {
        Box::pin(async { Some("A. Person".to_owned()) })
    }

    fn staff_phone<'a>(&'a self, number: &'a PersonalText) -> Waiting<'a, Option<bool>> {
        let staff = number.reveal_for(&Test).starts_with("+999000111");
        Box::pin(async move { Some(staff) })
    }
}

/// A provider that answers as the test says, and accepts where it says nothing.
pub(crate) struct Line {
    name: &'static str,
    channel: MessageChannel,
    /// Answers to hand-overs; nothing means that no answer ever comes.
    pub(crate) sends: Mutex<VecDeque<Option<Answer>>>,
    pub(crate) states: Mutex<VecDeque<Answer>>,
    pub(crate) domain: Mutex<Option<bool>>,
    /// What was handed over: key and text.
    pub(crate) taken: Mutex<Vec<(String, String)>>,
}

struct Test;

impl kit_class::Purpose for Test {
    fn name(&self) -> &'static str {
        "message.Send"
    }
}

impl Line {
    fn new(name: &'static str, channel: MessageChannel) -> Self {
        Self {
            name,
            channel,
            sends: Mutex::default(),
            states: Mutex::default(),
            domain: Mutex::default(),
            taken: Mutex::default(),
        }
    }

    pub(crate) fn sent(&self) -> usize {
        self.taken.lock().unwrap().len()
    }
}

impl Provider for Line {
    fn name(&self) -> &str {
        self.name
    }

    fn channel(&self) -> MessageChannel {
        self.channel
    }

    fn domain_authenticated(&self) -> Waiting<'_, Option<bool>> {
        let passed = *self.domain.lock().unwrap();
        Box::pin(async move { passed })
    }

    fn send<'a>(&'a self, parcel: &'a Parcel) -> Waiting<'a, Answer> {
        let text = parcel.text.reveal_for(&Test).clone();
        let mut taken = self.taken.lock().unwrap();
        taken.push((parcel.key.clone(), text));
        let reference = Code::parse(&format!("r{}-{}", self.name, taken.len())).unwrap();
        let answer = self.sends.lock().unwrap().pop_front();
        Box::pin(async move {
            match answer {
                Some(Some(answer)) => answer,
                Some(None) => core::future::pending().await,
                None => Answer::Accepted(reference),
            }
        })
    }

    fn status<'a>(&'a self, _: &'a str) -> Waiting<'a, Answer> {
        let answer = self.states.lock().unwrap().pop_front();
        Box::pin(async move { answer.unwrap_or(Answer::NotReceived) })
    }
}

/// The object storage: the hash of each file that exists.
#[derive(Default)]
pub(crate) struct Files(pub(crate) Mutex<BTreeMap<String, char>>);

impl Documents for Files {
    fn facts<'a>(&'a self, document: &'a str) -> Waiting<'a, Option<FileFacts>> {
        let found = self.0.lock().unwrap().get(document).copied();
        let facts = found.map(|digit| FileFacts {
            hash: Hash::parse(&digit.to_string().repeat(64)).unwrap(),
            signed: true,
            valid_from: Instant::from_unix_millis(1_800_000_000_000).unwrap(),
            valid_until: None,
        });
        Box::pin(async move { facts })
    }

    fn link<'a>(&'a self, document: &'a str) -> Waiting<'a, Option<WebAddress>> {
        let address = WebAddress::parse(&format!("https://files.example/{document}")).ok();
        Box::pin(async move { address })
    }
}

/// `card.GetMasked` as the test sets it: the digits of a card, or no answer ever; a card that
/// is not here is unknown.
#[derive(Default)]
pub(crate) struct Deck {
    pub(crate) cards: Mutex<BTreeMap<CardId, Option<String>>>,
    pub(crate) asked: Mutex<Vec<CardId>>,
}

impl Cards for Deck {
    fn last_four(&self, card: CardId) -> Waiting<'_, Option<PersonalText>> {
        self.asked.lock().unwrap().push(card);
        let found = self.cards.lock().unwrap().get(&card).cloned();
        Box::pin(async move {
            match found {
                Some(Some(digits)) => Some(PersonalText::new(digits)),
                Some(None) => core::future::pending().await,
                None => None,
            }
        })
    }
}

/// The audience: everybody listed, for the one known criterion.
#[derive(Default)]
pub(crate) struct Listed(pub(crate) Mutex<Vec<PartyId>>);

impl Audience for Listed {
    fn select<'a>(&'a self, criteria: &'a [(String, String)]) -> Waiting<'a, Option<Vec<PartyId>>> {
        let known = criteria.iter().all(|(name, _)| name == "segment");
        let all = self.0.lock().unwrap().clone();
        Box::pin(async move { known.then_some(all) })
    }
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) book: Arc<Texts>,
    pub(crate) people: Arc<Persons>,
    pub(crate) module: Arc<MessageModule>,
    pub(crate) files: Arc<Files>,
    pub(crate) audience: Arc<Listed>,
    pub(crate) deck: Arc<Deck>,
    /// `push-1`, `sms-1` and `sms-2`.
    pub(crate) providers: Vec<Arc<Line>>,
    pub(crate) mail: Arc<Line>,
    clock: Arc<FixedClock>,
    random: Arc<SeededRandom>,
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(messages::MIGRATIONS).await;
        let book = Arc::new(Texts {
            rules: Mutex::default(),
            stored: Mutex::default(),
            expiry: Mutex::default(),
            budget: Mutex::default(),
        });
        let people = Arc::new(Persons::default());
        let start = Instant::from_unix_millis(1_800_000_000_000).unwrap();
        let clock = Arc::new(FixedClock::new(start));
        let random = Arc::new(SeededRandom::new(1));
        let providers: Vec<_> = [
            ("push-1", MessageChannel::Push),
            ("sms-1", MessageChannel::Sms),
            ("sms-2", MessageChannel::Sms),
        ]
        .map(|(name, channel)| Arc::new(Line::new(name, channel)))
        .into();
        let mail = Arc::new(Line::new("mail-1", MessageChannel::Email));
        let files = Arc::new(Files::default());
        let audience = Arc::new(Listed::default());
        let deck = Arc::new(Deck::default());
        let module = Arc::new(
            MessageModule::new(
                book.clone(),
                people.clone(),
                Keys::new(&[1; 32], &[2; 32]).unwrap(),
                providers
                    .iter()
                    .cloned()
                    .chain([mail.clone()])
                    .map(|p| -> Arc<dyn Provider> { p })
                    .collect(),
                clock.clone(),
                random.clone(),
            )
            .with_audience(audience.clone())
            .with_documents(files.clone())
            .with_cards(deck.clone())
            .with_counter(db.context("message", "stf_1")),
        );
        Self {
            db,
            book,
            people,
            module,
            files,
            audience,
            deck,
            providers,
            mail,
            clock,
            random,
        }
    }

    /// A customer with a push address and a phone number.
    pub(crate) async fn person(&self) -> PartyId {
        self.register(PartyId::new(&*self.clock, &*self.random))
            .await
    }

    pub(crate) async fn register(&self, party: PartyId) -> PartyId {
        let reach = Reach {
            standing: Standing::Active,
            language: Language::parse("en").unwrap(),
            sms: true,
            email: false,
            marketing: false,
            utc_offset_minutes: 0,
            quiet: None,
            previous_sms: false,
            previous_email: false,
        };
        self.people.0.lock().unwrap().insert(party, reach);
        let device = DeviceId::new(&*self.clock, &*self.random);
        let token = PersonalText::new(format!("token-{party}"));
        let mut context = self.context();
        self.module
            .add_push_address(&mut context, party, device, &token, "android")
            .await
            .unwrap();
        party
    }

    pub(crate) fn change(&self, party: PartyId, change: impl FnOnce(&mut Reach)) {
        change(self.people.0.lock().unwrap().get_mut(&party).unwrap());
    }

    /// Runs a statement as the role of the module.
    pub(crate) fn by_hand(&self, statement: &str) -> Result<(), String> {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'message.Send', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE message_write";
        let batch = ["BEGIN", cause, role, statement, "COMMIT"];
        self.db.psql("message", &batch).map(drop)
    }

    /// The waits of everything that is queued are over.
    pub(crate) fn pass_time(&self) {
        let now = "UPDATE message.delivery SET due_at = now() - interval '1 second' \
                   WHERE state = 'queued'";
        self.by_hand(now).unwrap();
    }

    /// Hands over all that is due.
    pub(crate) async fn deliver(&self) {
        let mut context = self.context();
        while self.module.deliver_next(&mut context).await.unwrap() {}
    }

    pub(crate) fn count(&self, what: &str) -> String {
        self.db.ask(&format!("SELECT count(*) FROM message.{what}"))
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("message", "stf_1")
    }
}
