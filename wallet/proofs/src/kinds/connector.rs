// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `wallet-connector`: what a connector program has seen outside.

use super::{DAY, Kind, Single};
use crate::members::{Field, INSIDE, Members as _};
use crate::value::calendar::Date;
use crate::words::{Amount, Currency, Hash, MovementId, PartyId, Text};
use crate::{Instant, Object, Refusal, Value};

members! {
    /// `wallet-connector`: one thing that a connector program has seen outside.
    pub struct Connector {
        /// The registered connector.
        "connector" connector: Text,
        /// Reference of the external system.
        "external_ref" external_ref: Text,
        /// Hash of the message as it came.
        "raw_hash" raw_hash: Hash,
        /// What was seen, with the further members of its kind.
        "kind" seen: Seen,
    }
}

impl Kind for Connector {
    const TYP: &'static str = "wallet-connector";

    /// The answer to a name check is valid for 24 h. The contract names no time for the others.
    fn life(&self) -> Option<u64> {
        matches!(self.seen, Seen::Payee(_)).then_some(DAY)
    }
}

impl Single for Connector {}

/// What a connector program has seen. A receiver that needs one kind refuses the others.
#[derive(Clone, PartialEq, Eq)]
pub enum Seen {
    /// Money has come in.
    Inbound(InboundSeen),
    /// The answer to a name check.
    Payee(PayeeSeen),
    /// A payee charges an account.
    Debit(DebitSeen),
    /// What became of an instruction.
    Outcome(OutcomeSeen),
    /// The system of the bank has reserved money.
    Hold(HoldSeen),
    /// The processor asks for a card payment or an approval.
    Card(CardSeen),
    /// A person was recognised.
    Person(PersonSeen),
}

impl Field for Seen {
    fn put(&self, name: &str, into: &mut Object) -> Result<(), Refusal> {
        let kind = match self {
            Self::Inbound(seen) => seen.put(into, INSIDE).map(|()| "inbound"),
            Self::Payee(seen) => seen.put(into, INSIDE).map(|()| "payee"),
            Self::Debit(seen) => seen.put(into, INSIDE).map(|()| "debit"),
            Self::Outcome(seen) => seen.put(into, INSIDE).map(|()| "outcome"),
            Self::Hold(seen) => seen.put(into, INSIDE).map(|()| "hold"),
            Self::Card(seen) => seen.put(into, INSIDE).map(|()| "card"),
            Self::Person(seen) => seen.put(into, INSIDE).map(|()| "person"),
        }?;
        into.put(name, Value::Text(kind.into()))
    }

    fn take(name: &str, from: &mut Object) -> Result<Self, Refusal> {
        let Some(Value::Text(kind)) = from.take(name) else {
            return Err(Refusal::Content);
        };
        match kind.as_str() {
            "inbound" => InboundSeen::take(from, INSIDE).map(Self::Inbound),
            "payee" => PayeeSeen::take(from, INSIDE).map(Self::Payee),
            "debit" => DebitSeen::take(from, INSIDE).map(Self::Debit),
            "outcome" => OutcomeSeen::take(from, INSIDE).map(Self::Outcome),
            "hold" => HoldSeen::take(from, INSIDE).map(Self::Hold),
            "card" => CardSeen::take(from, INSIDE).map(Self::Card),
            "person" => PersonSeen::take(from, INSIDE).map(Self::Person),
            _ => Err(Refusal::Content),
        }
    }
}

members! {
    /// `inbound`: money has come in.
    pub struct InboundSeen {
        /// Amount.
        "amount" amount: Amount,
        /// Currency.
        "currency" currency: Currency,
        /// Destination in its machine form.
        "to" to: Text,
        /// Hash of the origin.
        "from_hash" from_hash: Hash,
        /// Time of the external system.
        "network_time" network_time: Instant,
    }
}

codes! {
    /// Whether a name fits an account.
    pub enum Match {
        /// The same name.
        Exact = "exact",
        /// Nearly the same name.
        Close = "close",
        /// Another name.
        None = "none",
        /// The receiving side did not check.
        NotChecked = "not_checked",
    }
}

members! {
    /// `payee`: the answer to a name check, for one destination.
    pub struct PayeeSeen {
        /// Hash of the destination.
        "to_hash" to_hash: Hash,
        /// Hash of the name as the receiving side gave it.
        "name_hash" name_hash: Hash,
        /// Whether the name fits.
        "match" matched: Match,
    }
}

members! {
    /// `debit`: a payee charges an account through a network. It says nothing about a mandate of
    /// the customer; the guard decides whether it is enough.
    pub struct DebitSeen {
        /// The payee as the network names it.
        "payee" payee: Text,
        /// Hash of the identifier of the payee.
        "payee_id_hash" payee_id_hash: Hash,
        /// Reference of the mandate that the payee holds.
        "mandate_ref" mandate_ref: Text,
        /// Hash of the account that is charged.
        "account_hash" account_hash: Hash,
        /// Amount.
        "amount" amount: Amount,
        /// Currency.
        "currency" currency: Currency,
        /// The day on which the account is charged.
        "day" day: Date,
    }
}

codes! {
    /// What became of an instruction.
    pub enum SeenResult {
        /// It was executed.
        Executed = "executed",
        /// It was not executed and no longer can be.
        NotExecuted = "not_executed",
        /// It is not known.
        Unknown = "unknown",
    }
}

members! {
    /// `outcome`: what became of an instruction.
    pub struct OutcomeSeen {
        /// Hash of the complete statement of the instruction.
        "instruction" instruction: Hash,
        /// Hash of the complete statement of the permit.
        "permit" permit: Hash,
        /// What became of it.
        "result" result: SeenResult,
        /// Time of the external system.
        "network_time" network_time: Instant,
    }
}

members! {
    /// `hold`: in connected mode the system of the bank has reserved money.
    pub struct HoldSeen {
        /// The account at the bank.
        "account" account: Text,
        /// The movement.
        "movement" movement: MovementId,
        /// Amount.
        "amount" amount: Amount,
        /// Currency.
        "currency" currency: Currency,
        /// Until when the money is reserved.
        "until" until: Instant,
    }
}

codes! {
    /// What the processor of cards asks for.
    pub enum CardAsk {
        /// A card payment.
        Payment = "payment",
        /// The approval of an online card payment.
        Approval = "approval",
    }
}

members! {
    /// `card`: the processor asks for a card payment, or for the approval of an online one.
    pub struct CardSeen {
        /// What is asked for.
        "asks" asks: CardAsk,
        /// The card.
        "card" card: Text,
        /// Amount.
        "amount" amount: Amount,
        /// Currency.
        "currency" currency: Currency,
        /// Code of the shop's trade.
        "merchant_code" merchant_code: Text,
        /// Hash of the name of the shop.
        "merchant_hash" merchant_hash: Hash,
        /// How the card was read.
        "entry" entry: Text,
    }
}

codes! {
    /// How a person was recognised.
    pub enum PersonWay {
        /// By the face.
        Face = "face",
        /// By a sign-in at the register of identities.
        SignIn = "sign_in",
        /// By a code.
        Code = "code",
    }
}

members! {
    /// `person`: a person was recognised. A doubt gives no statement.
    pub struct PersonSeen {
        /// The party.
        "subject" subject: PartyId,
        /// Hash of the content for which the check was asked; none outside a recovery.
        "content" content: Option<Hash>,
        /// How the person was recognised.
        "way" way: PersonWay,
        /// Time of the external system.
        "network_time" network_time: Instant,
    }
}
