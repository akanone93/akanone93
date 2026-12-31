// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs from other parts: rules and texts of the configuration, and what is
//! known of a person. All of it is read outside of transactions.

use core::fmt;
use core::future::Future;
use core::pin::Pin;
use core::time::Duration;

use kit_contract::{Code, Hash, Language, PersonalText, WebAddress};
use kit_ids::{CardId, Instant, PartyId};
use kit_money::Money;

use crate::{MessageCategory, MessageChannel, MessageTopic, MessageValue};

/// The answer of a port that may wait.
pub type Waiting<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The type of a placeholder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An amount of money.
    Money,
    /// A calendar date.
    Date,
    /// An account number of which only the end is shown.
    MaskedAccount,
    /// The name of a party.
    PartyName,
    /// Any other short text.
    Text,
}

/// A channel that a rule names beside the inbox, in the order of the rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// The channel.
    pub channel: MessageChannel,
    /// Only if the push before it is not reported as shown in time.
    pub after_push: bool,
}

/// One row of the active rules.
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one independent fact"
)]
pub struct Rule {
    /// The key of the text.
    pub template_key: Code,
    /// The role of the person in the event.
    pub to: String,
    /// The modules that may ask for this key with `message.Send`.
    pub senders: Vec<String>,
    /// The topic.
    pub topic: MessageTopic,
    /// The category of the inbox.
    pub category: MessageCategory,
    /// The outside channels.
    pub steps: Vec<Step>,
    /// Push and SMS at once.
    pub critical: bool,
    /// The message is about the closure of the relationship.
    pub closure: bool,
    /// Every placeholder that the text may use.
    pub placeholders: Vec<(String, Kind)>,
    /// What the person may choose (column "Off" of the rules).
    pub choice: Choice,
    /// The SMS goes out under the sender name for cash, with its permit (`GRD-077`).
    pub cash: bool,
    /// The notice also goes to the address before the change.
    pub also_previous: bool,
}

/// Whether a person can switch off the outside channels of a rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// No: preferences do not apply.
    Fixed,
    /// Yes.
    Any,
    /// Only to one channel.
    One,
}

/// Times that come from the settings.
#[derive(Clone, Copy, Debug)]
pub struct Timing {
    /// `message.pushWait`.
    pub push_wait: Duration,
    /// `message.expiry` of security messages.
    pub expiry_security: Duration,
    /// `message.expiry` of money messages.
    pub expiry_money: Duration,
    /// `message.expiry` of service messages.
    pub expiry_service: Duration,
    /// `message.expiry` of offers.
    pub expiry_offers: Duration,
    /// `message.resendLimit`.
    pub resend_limit: u32,
    /// `message.codeLimit` in 10 minutes.
    pub codes_short: u32,
    /// `message.codeLimit` in 24 hours.
    pub codes_day: u32,
    /// How long a provider may take to answer.
    pub provider_timeout: Duration,
    /// The first pause before a repeat; each further one is twice as long.
    pub retry_pause: Duration,
    /// Attempts with one provider before the next one.
    pub tries: u32,
    /// `message.maxSmsParts`.
    pub max_sms_parts: u32,
    /// What one SMS part costs; nothing if it is not known.
    pub sms_part_cost: Option<Money>,
    /// `message.smsBudget` of a month; nothing for none.
    pub sms_budget: Option<Money>,
    /// `message.offersPerDay`.
    pub offers_per_day: u32,
    /// `message.quietHours` as minutes after local midnight: from, to.
    pub quiet: (u16, u16),
    /// `message.bulkRate` per second.
    pub bulk_rate: u32,
    /// `message.bulkFailShare` in percent.
    pub bulk_fail_percent: u32,
    /// `message.emailCodeTries`.
    pub email_code_tries: u32,
    /// `message.emailCodeLifetime`.
    pub email_code_lifetime: Duration,
    /// `message.pushFailures`.
    pub push_failures: u32,
    /// `consent.retention` of messages; nothing keeps them.
    pub retention: Option<Duration>,
}

impl Timing {
    /// The time after which a message of this topic goes out no more.
    #[must_use]
    pub const fn expiry(&self, topic: MessageTopic) -> Duration {
        match topic {
            MessageTopic::Money => self.expiry_money,
            MessageTopic::Service => self.expiry_service,
            MessageTopic::Offers => self.expiry_offers,
            MessageTopic::Security => self.expiry_security,
        }
    }
}

/// The rules, the texts of the approved text pack and the settings.
pub trait Book: Send + Sync {
    /// The rules of an event; none for an event without a row.
    fn rules(&self, event: &str) -> Vec<Rule>;
    /// The rule of a key that a module sends.
    fn rule_of(&self, template_key: &str) -> Option<Rule>;
    /// The digest of the approved release.
    fn release(&self) -> String;
    /// Every rule in force.
    fn all_rules(&self) -> Vec<Rule>;
    /// The name of the institution.
    fn institution(&self) -> String;
    /// The first language of the institution.
    fn default_language(&self) -> Language;
    /// The text `message.<key>.<channel>` of a release.
    fn text(
        &self,
        release: &str,
        key: &str,
        channel: MessageChannel,
        language: &Language,
    ) -> Option<String>;
    /// The words of a language that stand beside its texts in a release; nothing where the
    /// release has none for it.
    fn words(&self, release: &str, language: &Language) -> Option<Words>;
    /// The settings in force.
    fn timing(&self) -> Timing;
}

/// The words of one language by which a request for a secret is known (MSG-022).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Words {
    /// What must not be asked for: PIN, password, code.
    pub secrets: Vec<String>,
    /// The verbs and phrases that ask.
    pub asks: Vec<String>,
    /// The words that turn asking into a warning.
    pub negations: Vec<String>,
}

/// Whether the relationship with a party goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// A customer.
    Active,
    /// The relationship is closed.
    Closed,
    /// The person died.
    Deceased,
    /// The data were erased.
    Erased,
}

/// What is known of a person for reaching them. No address is here.
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one independent fact"
)]
pub struct Reach {
    /// The relationship.
    pub standing: Standing,
    /// The language of the person.
    pub language: Language,
    /// A verified phone number exists.
    pub sms: bool,
    /// A confirmed email address exists.
    pub email: bool,
    /// The consent `marketing` is current.
    pub marketing: bool,
    /// The offset of the person's time zone from UTC in minutes.
    pub utc_offset_minutes: i16,
    /// Quiet hours of the person, if other than the setting.
    pub quiet: Option<(u16, u16)>,
    /// A phone number before the last change exists.
    pub previous_sms: bool,
    /// An email address before the last change exists.
    pub previous_email: bool,
}

/// Another module did not answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Silent;

/// What other modules know of a party.
pub trait People: Send + Sync {
    /// Nothing where there is no such party; a fault where nobody can say it now. It is never
    /// guessed, and a message is not given up for a fault that passes.
    fn reach(&self, party: PartyId) -> Waiting<'_, Result<Option<Reach>, Silent>>;
    /// The name that is shown.
    fn name<'a>(&'a self, party: PartyId, language: &'a Language) -> Waiting<'a, Option<String>>;
    /// Whether the number is a phone registered for a staff member.
    fn staff_phone<'a>(&'a self, number: &'a PersonalText) -> Waiting<'a, Option<bool>>;
}

/// What the object storage says of a file.
#[derive(Clone, Debug)]
pub struct FileFacts {
    /// The hash of the file as it is stored now.
    pub hash: Hash,
    /// The file is a PDF with a signature that verifies.
    pub signed: bool,
    /// The date of the document.
    pub valid_from: Instant,
    /// Until when it is valid.
    pub valid_until: Option<Instant>,
}

/// The files of documents.
pub trait Documents: Send + Sync {
    /// Nothing for a missing file.
    fn facts<'a>(&'a self, document: &'a str) -> Waiting<'a, Option<FileFacts>>;
    /// A short lived address of the file.
    fn link<'a>(&'a self, document: &'a str) -> Waiting<'a, Option<WebAddress>>;
}

/// The cards, asked through `card.GetMasked`.
pub trait Cards: Send + Sync {
    /// The last four digits of a card; nothing where the card is unknown or has none.
    fn last_four(&self, card: CardId) -> Waiting<'_, Option<PersonalText>>;
}

/// The audience of bulk messages.
pub trait Audience: Send + Sync {
    /// The persons of the criteria; nothing for a criterion that is not known.
    fn select<'a>(&'a self, criteria: &'a [(String, String)]) -> Waiting<'a, Option<Vec<PartyId>>>;
}

/// An event of another module as the rules see it.
#[derive(Clone)]
pub struct Happening {
    /// The ID of the event.
    pub id: String,
    /// The name of the event.
    pub event: String,
    /// The entity it is about.
    pub subject: String,
    /// The card the event is about, if it is about one.
    pub card: Option<CardId>,
    /// When it happened.
    pub at: Instant,
    /// The persons of the event with their roles.
    pub persons: Vec<(String, PartyId)>,
    /// The values for the placeholders.
    pub values: Vec<MessageValue>,
}

impl fmt::Debug for Happening {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Happening({} {})", self.event, self.id)
    }
}

/// One text to hand over.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a rule of its own of the hand-over"
)]
pub struct Parcel {
    /// The same key for the same content; a provider that accepts it twice hands over once.
    pub key: String,
    /// The person, whose address the provider connection knows.
    pub party: Option<PartyId>,
    /// The number, for a code to a person without a party.
    pub number: Option<PersonalText>,
    /// The text.
    pub text: PersonalText,
    /// Staff send the message again.
    pub again: bool,
    /// The push address of a push.
    pub push_token: Option<PersonalText>,
    /// To the address before the change.
    pub previous: bool,
    /// Under the sender name for cash (`GRD-077`).
    pub cash: bool,
    /// The text holds a one-time code: nobody on the way stores it (`MSG-048`).
    pub code: bool,
    /// Not handed over after this time (`MSG-018`).
    pub until: Instant,
}

impl fmt::Debug for Parcel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Parcel({})", self.key)
    }
}

/// What a provider said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Taken over, under this reference.
    Accepted(Code),
    /// Never will be taken with this content.
    Refused,
    /// The provider has nothing under this key.
    NotReceived,
    /// Nobody knows.
    Unclear,
}

/// A provider of one channel.
pub trait Provider: Send + Sync {
    /// Its code.
    fn name(&self) -> &str;
    /// Its channel.
    fn channel(&self) -> MessageChannel;
    /// Hands one text over.
    fn send<'a>(&'a self, parcel: &'a Parcel) -> Waiting<'a, Answer>;
    /// Asks for the state of an earlier hand-over (`GetStatus`).
    fn status<'a>(&'a self, key: &'a str) -> Waiting<'a, Answer>;
    /// Whether the domain of the sender has valid SPF, DKIM and DMARC records; nothing if that
    /// is not known.
    fn domain_authenticated(&self) -> Waiting<'_, Option<bool>> {
        Box::pin(async { None })
    }
}
