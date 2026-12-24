// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements about a person: session, PIN, line of the operator, software of a company.

use super::{Common, DAY, Kind, Single, Token};
use crate::words::{AgentId, Amount, Currency, Hash, PartyId, SessionId, StaffId, Text, Word};
use crate::{Destination, Instant, Label, Line, Name, Phone, Refusal};
use alloc::string::String;

const MINUTE: u64 = 60_000;

codes! {
    /// The way by which a person reaches the cell.
    pub enum Channel {
        /// The app.
        App = "app",
        /// The line of an operator, with a page of plain text.
        Ussd = "ussd",
        /// The business portal.
        Business = "business",
        /// An interface for partners.
        Partner = "partner",
    }
}

codes! {
    /// What a PIN is asked for. It follows from the act.
    pub enum PinPurpose {
        /// A payment or another approval.
        Approve = "approve",
        /// A new PIN.
        Change = "change",
        /// The sign-in.
        SignIn = "sign_in",
        /// Private pages on USSD.
        View = "view",
    }
}

codes! {
    /// In which role a person acts.
    pub enum Role {
        /// For oneself.
        Customer = "customer",
        /// For an outlet of an agent.
        Agent = "agent",
        /// For a merchant.
        Merchant = "merchant",
        /// For a company.
        Business = "business",
        /// For a partner.
        Partner = "partner",
    }
}

codes! {
    /// How a person has signed in.
    pub enum SignInWay {
        /// With the PIN.
        Pin = "pin",
        /// With finger or face on the phone.
        Device = "device",
        /// With the key of a browser.
        Key = "key",
        /// With a code.
        Code = "code",
        /// Not at all: a menu on USSD without PIN.
        None = "none",
    }
}

/// The party or outlet for which a person acts.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ActingFor {
    /// A company, merchant, partner or child.
    Party(PartyId),
    /// An outlet of an agent.
    Outlet(AgentId),
}

impl Word for ActingFor {
    fn guess(text: &str) -> Option<Self> {
        PartyId::guess(text)
            .map(Self::Party)
            .or_else(|| AgentId::guess(text).map(Self::Outlet))
    }

    fn write(&self) -> String {
        match self {
            Self::Party(id) => id.write(),
            Self::Outlet(id) => id.write(),
        }
    }
}

members! {
    /// `wallet-session`: the session token of a person, signed by `identity`.
    pub struct Session {
        /// The person.
        "sub" subject: PartyId,
        /// The session.
        "sid" session: SessionId,
        /// The role.
        "role" role: Role,
        /// For whom the person acts, if not for oneself.
        "for" acting_for: Option<ActingFor>,
        /// Thumbprint of the key that signs the requests; on USSD the ID of the operator's
        /// session.
        "cnf" bound_to: Text,
        /// The channel.
        "chan" channel: Channel,
        /// How the person has signed in.
        "way" way: SignInWay,
        /// When the person has signed in.
        "at" at: Instant,
    }
}

impl Session {
    /// The thumbprint of the key that signs the requests of this session; none on USSD.
    #[must_use]
    pub fn key(&self) -> Option<Hash> {
        match self.channel {
            Channel::Ussd => None,
            Channel::App | Channel::Business | Channel::Partner => {
                Hash::read(self.bound_to.as_str()).ok()
            }
        }
    }
}

impl Kind for Session {
    const TYP: &'static str = "wallet-session";

    fn life(&self) -> Option<u64> {
        Some(5 * MINUTE)
    }

    /// Only USSD has a session without a key or without a sign-in.
    fn fits(&self, common: &Common) -> bool {
        let ussd = self.channel == Channel::Ussd;
        self.key().is_some() != ussd
            && (ussd || self.way != SignInWay::None)
            && self.at <= common.iat
    }
}

members! {
    /// `wallet-staff-session`: the session token of a staff person, signed by `staff`. It names
    /// no right.
    pub struct StaffSession {
        /// The staff person.
        "sub" subject: StaffId,
        /// The session.
        "sid" session: SessionId,
        /// Thumbprint of the key of the browser.
        "cnf" key: Hash,
    }
}

impl Kind for StaffSession {
    const TYP: &'static str = "wallet-staff-session";
}

codes! {
    /// Where a PIN was entered.
    pub enum PinChannel {
        /// In the app.
        App = "app",
        /// On the line of an operator.
        Ussd = "ussd",
    }
}

codes! {
    /// How the present PIN was set.
    pub enum PinWay {
        /// It is the first one.
        First = "first",
        /// With the PIN before.
        Changed = "changed",
        /// With the proofs of a recovery.
        Recovered = "recovered",
    }
}

members! {
    /// `wallet-pin-proof`: the PIN service has seen the right PIN for exactly these signed bytes.
    pub struct PinProof {
        /// The person.
        "sub" subject: PartyId,
        /// What the PIN was asked for.
        "purpose" purpose: PinPurpose,
        /// Hash of the signed bytes: cell, content and what was shown.
        "sh" signed_hash: Hash,
        /// Where it was entered.
        "channel" channel: PinChannel,
        /// The device, or the session on USSD.
        "device" device: Text,
        /// When the present PIN was set.
        "pin_set" set_at: Instant,
        /// How it was set.
        "pin_way" set_by: PinWay,
    }
}

impl Kind for PinProof {
    const TYP: &'static str = "wallet-pin-proof";

    fn life(&self) -> Option<u64> {
        Some(5 * MINUTE)
    }

    fn fits(&self, common: &Common) -> bool {
        self.set_at <= common.iat
    }
}

codes! {
    /// What the gateway of USSD has seen.
    pub enum UssdInputKind {
        /// Somebody has dialled.
        Start = "start",
        /// Somebody has typed a secret, which is sealed in an envelope.
        Secret = "secret",
    }
}

members! {
    /// `wallet-ussd-input`: the gateway has seen this on the line of the operator.
    pub struct UssdInput {
        /// The session on USSD.
        "session" session: Text,
        /// What was seen.
        "kind" kind: UssdInputKind,
        /// Hash of the phone number, or of the envelope.
        "hash" hash: Hash,
    }
}

impl UssdInput {
    /// The gateway got this number from the operator at the beginning of the session.
    #[must_use]
    pub fn start(session: Text, number: &Phone) -> Self {
        Self {
            session,
            kind: UssdInputKind::Start,
            hash: Hash::of(number.write().as_bytes()),
        }
    }

    /// The gateway has sealed this envelope from digits that were typed in the session.
    #[must_use]
    pub fn secret(session: Text, envelope: &[u8]) -> Self {
        Self {
            session,
            kind: UssdInputKind::Secret,
            hash: Hash::of(envelope),
        }
    }

    /// Refuses a statement about another session, another number, or an envelope.
    ///
    /// # Errors
    /// [`Refusal::Differs`].
    pub fn proves_start(&self, session: &Text, number: &Phone) -> Result<(), Refusal> {
        self.is(&Self::start(session.clone(), number))
    }

    /// Refuses a statement about another session, another envelope, or the start of a session.
    ///
    /// # Errors
    /// [`Refusal::Differs`].
    pub fn proves_secret(&self, session: &Text, envelope: &[u8]) -> Result<(), Refusal> {
        self.is(&Self::secret(session.clone(), envelope))
    }

    fn is(&self, expected: &Self) -> Result<(), Refusal> {
        if self == expected {
            Ok(())
        } else {
            Err(Refusal::Differs)
        }
    }
}

impl Kind for UssdInput {
    const TYP: &'static str = "wallet-ussd-input";
}

/// The reference that a company gives to a payment: 1 to 35 characters, with the rules of
/// [`Line`]. It cannot be printed.
#[derive(Clone, PartialEq, Eq)]
pub struct CompanyReference(Line);

impl Word for CompanyReference {
    fn guess(text: &str) -> Option<Self> {
        let short = text.chars().count() <= 35;
        Line::guess(text).filter(|_| short).map(Self)
    }

    fn write(&self) -> String {
        self.0.write()
    }
}

members! {
    /// `wallet-software`: the software of a company orders one payment. The issuer is the ID of
    /// the technical user, and the only audience is the cell. It is signed with the payment key of
    /// the technical user, a second key beside the one that signs the requests: a receiver
    /// registers only the payment key for this type.
    pub struct Software {
        /// Number of the wallet or account that pays.
        "from" from: Label,
        /// The destination.
        "to" to: Destination,
        /// Name of the supplier as the company has entered it.
        "to_name" to_name: Name,
        /// The amount.
        "amount" amount: Amount,
        /// The currency.
        "currency" currency: Currency,
        /// Reference of the company.
        "reference" reference: CompanyReference,
    }
}

impl Kind for Software {
    const TYP: &'static str = "wallet-software";
    const LONGEST: u64 = DAY;

    fn fits(&self, common: &Common) -> bool {
        let cell = common.cell.write();
        matches!(common.aud.as_slice(), [only] if only.as_str() == cell)
            && is_uuid(common.jti.as_str())
    }
}

impl Token for Session {}
impl Token for StaffSession {}
impl Single for PinProof {}
impl Single for UssdInput {}
impl Single for Software {}

/// A UUID in its form of RFC 9562: small hexadecimal digits in groups of 8, 4, 4, 4 and 12.
fn is_uuid(text: &str) -> bool {
    let lengths = [8, 4, 4, 4, 12];
    text.split('-').map(str::len).eq(lengths)
        && text
            .bytes()
            .all(|letter| matches!(letter, b'0'..=b'9' | b'a'..=b'f' | b'-'))
}
