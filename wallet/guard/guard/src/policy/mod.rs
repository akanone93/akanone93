// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The caps and settings of the guard as one signed document, with the bounds that no signature
//! can move.

pub(crate) mod bounds;

use proofs::{Currency, Exit, Hash, Instant, Money, MovementType, ProofClass, Refusal, Word as _};

use crate::canonical::Sheet;

/// The largest damage that is acceptable, for one subject and time (`modules/guard.md` §4.5).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum CapKind {
    /// One permit, by class.
    Single,
    /// One payer in 24 h.
    PartyDay,
    /// One payer in a quiet period in 24 h.
    QuietDay,
    /// One payer with evidence from USSD in 24 h.
    UssdDay,
    /// One unregistered destination of all payers in 24 h.
    DestinationDay,
    /// One registered destination in 24 h: its own value, of which the policy names the part that
    /// counts while the caps are reduced.
    RegisteredDay,
    /// One exit in a minute.
    ExitMinute,
    /// One exit in an hour.
    ExitHour,
    /// One exit on a business day.
    ExitDay,
    /// One movement type of the class `rule` on a day.
    RuleDay,
    /// One debit of the class `debit`. Without this cap the class is off.
    DebitSingle,
    /// The class `debit` of one payer in 24 h.
    DebitDay,
    /// The class `staff` on a day.
    StaffDay,
    /// New approval keys of the cell in an hour.
    NewKeysHour,
}

impl CapKind {
    pub(crate) const ALL: [Self; 14] = [
        Self::Single,
        Self::PartyDay,
        Self::QuietDay,
        Self::UssdDay,
        Self::DestinationDay,
        Self::RegisteredDay,
        Self::ExitMinute,
        Self::ExitHour,
        Self::ExitDay,
        Self::RuleDay,
        Self::DebitSingle,
        Self::DebitDay,
        Self::StaffDay,
        Self::NewKeysHour,
    ];

    /// The name of the contract.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::PartyDay => "party_day",
            Self::QuietDay => "quiet_day",
            Self::UssdDay => "ussd_day",
            Self::DestinationDay => "destination_day",
            Self::RegisteredDay => "registered_day",
            Self::ExitMinute => "exit_minute",
            Self::ExitHour => "exit_hour",
            Self::ExitDay => "exit_day",
            Self::RuleDay => "rule_day",
            Self::DebitSingle => "debit_single",
            Self::DebitDay => "debit_day",
            Self::StaffDay => "staff_day",
            Self::NewKeysHour => "new_keys_hour",
        }
    }

    /// Whether the cap is one of a single person, whose refusal is no news for the watch.
    pub(crate) const fn is_personal(self) -> bool {
        matches!(
            self,
            Self::Single
                | Self::PartyDay
                | Self::QuietDay
                | Self::UssdDay
                | Self::DebitSingle
                | Self::DebitDay
        )
    }
}

/// What a cap belongs to within its kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CapOf {
    /// Nothing further.
    All,
    /// An exit; only for the caps of an exit.
    Exit(Exit),
    /// A type of movement; only for `rule_day`.
    Type(MovementType),
    /// A class; only for `single`.
    Class(ProofClass),
}

/// The value of a cap.
#[derive(Clone, PartialEq, Eq)]
pub enum CapValue {
    /// An amount.
    Amount(Money),
    /// A number.
    Count(u32),
}

/// One cap of a policy. A cap in amount and number, or in several currencies, stands in several
/// entries.
#[derive(Clone, PartialEq, Eq)]
pub struct Cap {
    /// Kind.
    pub kind: CapKind,
    /// What it belongs to.
    pub of: CapOf,
    /// The value.
    pub value: CapValue,
    /// The value while cover is missing or the watch has tightened, in the same unit.
    pub reduced: CapValue,
}

/// The settings and caps as they are signed. Times are in milliseconds.
#[derive(Clone, PartialEq, Eq)]
pub struct PolicyContent {
    /// The setting `guard.quietPeriod`.
    pub quiet_period: u64,
    /// The setting `guard.destinationWait`.
    pub destination_wait: u64,
    /// The setting `guard.staffStep`, one amount for each currency.
    pub staff_step: Vec<Money>,
    /// The setting `guard.loosenWait`.
    pub loosen_wait: u64,
    /// The setting `guard.coverWait`.
    pub cover_wait: u64,
    /// The setting `guard.coverAllowance`, one amount for each currency.
    pub cover_allowance: Vec<Money>,
    /// The setting `guard.watchSilence`.
    pub watch_silence: u64,
    /// The setting `guard.watchSilenceStop`.
    pub watch_silence_stop: u64,
    /// The setting `guard.cardDeadline`.
    pub card_deadline: u64,
    /// The setting `guard.signRate`, signatures in a minute.
    pub sign_rate: u32,
    /// The amount from which two different proofs are demanded (`modules/guard.md` §2.6), for
    /// each class and currency. Where none is named, they are demanded at every amount.
    pub two_proofs_from: Vec<(ProofClass, Money)>,
    /// The setting `guard.caps`.
    pub caps: Vec<Cap>,
}

/// One version of the policy as it stands in the register.
#[derive(Clone, PartialEq, Eq)]
pub struct Policy {
    /// Version, beginning with 1.
    pub version: u32,
    /// Settings and caps.
    pub content: PolicyContent,
    /// Hash of the content.
    pub digest: Hash,
    /// From when on it acts; none before the second signature.
    pub effective_at: Option<Instant>,
}

impl CapOf {
    pub(crate) fn write(self) -> String {
        match self {
            Self::All => "-".into(),
            Self::Exit(exit) => exit.write(),
            Self::Type(movement) => movement.write(),
            Self::Class(class) => class.write(),
        }
    }
}

impl CapValue {
    pub(crate) fn write(&self) -> String {
        match self {
            Self::Amount(money) => format!("{} {}", money.minor_units(), money.currency().write()),
            Self::Count(count) => count.to_string(),
        }
    }

    pub(crate) fn read(text: &str) -> Option<Self> {
        let Some((amount, currency)) = text.split_once(' ') else {
            return text.parse().ok().map(Self::Count);
        };
        let currency = Currency::read(currency).ok()?;
        Money::new(amount.parse().ok()?, currency)
            .ok()
            .map(Self::Amount)
    }

    /// The number of smallest units or things.
    pub(crate) fn number(&self) -> u64 {
        match self {
            Self::Amount(money) => money.minor_units(),
            Self::Count(count) => u64::from(*count),
        }
    }

    /// Whether both count the same thing.
    pub(crate) fn same_unit(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Amount(one), Self::Amount(other)) => one.currency() == other.currency(),
            (Self::Count(_), Self::Count(_)) => true,
            _ => false,
        }
    }
}

impl Cap {
    /// Whether both limit the same thing for the same subject.
    pub(crate) fn same_place(&self, other: &Self) -> bool {
        self.kind == other.kind && self.of == other.of && self.value.same_unit(&other.value)
    }

    fn write(&self) -> String {
        format!(
            "{};{};{};{}",
            self.kind.name(),
            self.of.write(),
            self.value.write(),
            self.reduced.write()
        )
    }

    fn read(text: &str) -> Option<Self> {
        let mut parts = text.split(';');
        let (name, of) = (parts.next()?, parts.next()?);
        let kind = CapKind::ALL.into_iter().find(|kind| kind.name() == name)?;
        let of = match kind {
            CapKind::ExitMinute | CapKind::ExitHour | CapKind::ExitDay => {
                CapOf::Exit(Exit::read(of).ok()?)
            }
            CapKind::RuleDay => CapOf::Type(MovementType::read(of).ok()?),
            CapKind::Single => CapOf::Class(ProofClass::read(of).ok()?),
            _ => CapOf::All,
        };
        Some(Self {
            kind,
            of,
            value: CapValue::read(parts.next()?)?,
            reduced: CapValue::read(parts.next()?)?,
        })
    }
}

impl PolicyContent {
    /// The complete content whose hash the signatures name in `digest`: the members of the
    /// interface in canonical form, times in milliseconds, each cap as
    /// `<kind>;<exit, type, class or ->;<value>;<reduced value>` with values in smallest units.
    ///
    /// # Errors
    /// The refusal of the canonical form, for example for an empty value.
    pub fn complete(&self) -> Result<String, Refusal> {
        let money = |amounts: &[Money]| {
            let write = |money: &Money| CapValue::Amount(money.clone()).write();
            amounts.iter().map(write).collect()
        };
        Sheet::default()
            .text("quiet_period", self.quiet_period.to_string())
            .text("destination_wait", self.destination_wait.to_string())
            .list("staff_step", money(&self.staff_step))
            .text("loosen_wait", self.loosen_wait.to_string())
            .text("cover_wait", self.cover_wait.to_string())
            .list("cover_allowance", money(&self.cover_allowance))
            .text("watch_silence", self.watch_silence.to_string())
            .text("watch_silence_stop", self.watch_silence_stop.to_string())
            .text("card_deadline", self.card_deadline.to_string())
            .text("sign_rate", self.sign_rate.to_string())
            .list(
                "two_proofs_from",
                self.two_proofs_from.iter().map(two_proofs_word).collect(),
            )
            .list("caps", self.caps.iter().map(Cap::write).collect())
            .write()
    }

    /// Reads what [`PolicyContent::complete`] has written. Refuses every other form.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        use proofs::{Object, Value};
        let mut object = Object::read(text.as_bytes(), 1 << 20).ok()?;
        let mut list = |name: &str| match object.take(name) {
            Some(Value::List(values)) => Some(values),
            None => Some(Vec::new()),
            Some(Value::Text(_)) => None,
        };
        let money = |values: Vec<String>| {
            let read = |text: &String| match CapValue::read(text)? {
                CapValue::Amount(money) => Some(money),
                CapValue::Count(_) => None,
            };
            values.iter().map(read).collect::<Option<Vec<Money>>>()
        };
        let staff_step = money(list("staff_step")?)?;
        let cover_allowance = money(list("cover_allowance")?)?;
        let two_proofs_from = list("two_proofs_from")?;
        let two_proofs_from = two_proofs_from
            .iter()
            .map(|entry| two_proofs_read(entry))
            .collect::<Option<Vec<_>>>()?;
        let caps = list("caps")?;
        let caps = caps.iter().map(|cap| Cap::read(cap));
        let caps = caps.collect::<Option<Vec<Cap>>>()?;
        let mut number = |name: &str| match object.take(name) {
            Some(Value::Text(text)) => text.parse::<u64>().ok(),
            _ => None,
        };
        let content = Self {
            quiet_period: number("quiet_period")?,
            destination_wait: number("destination_wait")?,
            staff_step,
            loosen_wait: number("loosen_wait")?,
            cover_wait: number("cover_wait")?,
            cover_allowance,
            watch_silence: number("watch_silence")?,
            watch_silence_stop: number("watch_silence_stop")?,
            card_deadline: number("card_deadline")?,
            sign_rate: u32::try_from(number("sign_rate")?).ok()?,
            two_proofs_from,
            caps,
        };
        (content.complete().ok()? == text).then_some(content)
    }

    /// The caps of this kind and subject.
    pub(crate) fn caps(&self, kind: CapKind, of: CapOf) -> impl Iterator<Item = &Cap> {
        self.caps
            .iter()
            .filter(move |cap| cap.kind == kind && cap.of == of)
    }

    /// The amount of a setting that has one for each currency; none if this one is missing.
    pub(crate) fn amount_of(amounts: &[Money], currency: &Currency) -> Option<u64> {
        amounts
            .iter()
            .find(|money| money.currency() == currency)
            .map(Money::minor_units)
    }
}

/// `<class>;<smallest units> <currency>`.
fn two_proofs_word((class, money): &(ProofClass, Money)) -> String {
    use proofs::Word as _;
    format!(
        "{};{}",
        class.write(),
        CapValue::Amount(money.clone()).write()
    )
}

fn two_proofs_read(text: &str) -> Option<(ProofClass, Money)> {
    use proofs::Word as _;
    let (class, amount) = text.split_once(';')?;
    let CapValue::Amount(money) = CapValue::read(amount)? else {
        return None;
    };
    Some((ProofClass::read(class).ok()?, money))
}
