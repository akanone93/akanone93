// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs from parts that it does not own. Every other part may be hostile or
//! silent: an answer that is not a clear yes is no yes.

use core::fmt;
use core::future::Future;
use core::pin::Pin;
use core::time::Duration;

use kit_ids::{CardId, Instant, PartyId};
use kit_money::Money;

/// A step that is awaited.
pub type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The answer of a step at a system outside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said<T> {
    /// It is done.
    Done(T),
    /// It is refused; nothing was done.
    Refused,
    /// Nothing is known.
    Unconfirmed,
}

/// The order of a card at the processor. Holds the printed name, so it has no `Debug`.
#[derive(Clone)]
pub struct Issue {
    /// The unique key of the order (`CRD-014`).
    pub key: CardId,
    /// Kind, as `wallet`.
    pub kind: String,
    /// Form, as `virtual`.
    pub form: String,
    /// Product.
    pub product: String,
    /// Design.
    pub design: String,
    /// Who uses the card.
    pub holder: PartyId,
    /// The name to print; personal.
    pub name_on_card: String,
    /// Where the money comes from.
    pub funding: String,
    /// A verified address for a physical card.
    pub address_ref: Option<String>,
    /// A branch for a physical card.
    pub branch_code: Option<String>,
    /// Who decides for the holder, whose verified address is as good as the own one.
    pub controller: Option<PartyId>,
    /// The card that this one replaces.
    pub replaces: Option<Replaced>,
}

/// A card that gets a successor.
#[derive(Clone)]
pub struct Replaced {
    /// Its reference at the processor.
    pub card_ref: String,
    /// `lost`, `stolen`, `damaged` or `renewal`.
    pub reason: &'static str,
}

/// What the processor says about a card that it has made.
#[derive(Clone, PartialEq, Eq)]
pub struct Issued {
    /// The name of the connector of the processor; only it may report about the card.
    pub connector: String,
    /// Reference of the card at the processor; secret.
    pub card_ref: String,
    /// The last four digits.
    pub last_four: String,
    /// Year and month, as `2029-12`.
    pub expiry_month: String,
    /// Card scheme.
    pub scheme: String,
}

impl fmt::Debug for Issued {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Issued")
    }
}

/// How the holder shows that the card is in the hand.
#[derive(Clone, PartialEq, Eq)]
pub enum Proof {
    /// The last four digits.
    LastFour(String),
    /// A reading of the card by the component of the processor.
    Component(String),
}

/// The controls as the processor needs them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessorControls {
    /// Online, abroad, contactless, cash machine, magnetic stripe.
    pub switches: [bool; 5],
    /// The currency of the card.
    pub currency: kit_money::Currency,
    /// Limits of a payment, a day and a month in the card currency.
    pub limits: [Option<i64>; 3],
    /// Blocked categories.
    pub blocked_categories: Vec<String>,
    /// Allowed countries; none means all.
    pub regions: Vec<String>,
    /// Blocked shops.
    pub blocked_merchants: Vec<String>,
    /// Stand-in limits of a payment and a day; zero for a card that does not work (`CRD-049`).
    pub stand_in: [i64; 2],
}

/// A session of the component of the processor. It is handed on and kept nowhere.
#[derive(Clone, PartialEq, Eq)]
pub struct Session {
    /// The secret of the session.
    pub token: String,
    /// Its end.
    pub expires_at: Instant,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Session")
    }
}

/// The certified card processor.
pub trait CardProcessor: Send + Sync {
    /// Makes a card; the same key gives the same card.
    fn issue<'a>(&'a self, order: &'a Issue) -> Later<'a, Said<Issued>>;
    /// Activates a card.
    fn activate<'a>(&'a self, card_ref: &'a str, proof: &'a Proof) -> Later<'a, Said<()>>;
    /// Sets `active`, `frozen`, `blocked` or `cancelled` with its reason.
    fn set_state<'a>(
        &'a self,
        card_ref: &'a str,
        state: &'a str,
        reason: &'a str,
    ) -> Later<'a, Said<()>>;
    /// Gives the controls.
    fn set_controls<'a>(
        &'a self,
        card_ref: &'a str,
        controls: &'a ProcessorControls,
    ) -> Later<'a, Said<()>>;
    /// Declines an online payment. An approval goes through `movement`, never here.
    fn decline_online<'a>(&'a self, approval_ref: &'a str) -> Later<'a, Said<()>>;
    /// Hands the approval over to the method of `card.onlineFallback`.
    fn fall_back<'a>(&'a self, approval_ref: &'a str, method: &'a str) -> Later<'a, Said<()>>;
    /// The data with which this phone takes a token of the card; handed on, kept nowhere. The
    /// same key starts nothing anew and gives the same data.
    fn start_provisioning<'a>(
        &'a self,
        key: &'a str,
        card_ref: &'a str,
        phone_wallet: &'a str,
        device_data: &'a str,
    ) -> Later<'a, Said<String>>;
    /// Removes a token.
    fn remove_token<'a>(&'a self, card_ref: &'a str, token_ref: &'a str) -> Later<'a, Said<()>>;
    /// Moves a token to the card that replaces its card, where the scheme allows.
    fn move_token<'a>(&'a self, token_ref: &'a str, card_ref: &'a str) -> Later<'a, Said<()>>;
    /// Files a dispute; the same key files nothing anew.
    fn raise_dispute<'a>(&'a self, filing: &'a Filing) -> Later<'a, Said<Filed>>;
    /// Adds documents to a filed dispute; refused means that they are not accepted.
    fn add_evidence<'a>(
        &'a self,
        reference: &'a str,
        documents: &'a [String],
    ) -> Later<'a, Said<()>>;
    /// Withdraws a filed dispute.
    fn withdraw_dispute<'a>(&'a self, reference: &'a str) -> Later<'a, Said<()>>;
    /// Asks what a machine gave after a yes to this question; nothing means no cash.
    fn cash_outcome<'a>(&'a self, request_ref: &'a str) -> Later<'a, Said<Option<Money>>>;
    /// Starts a session for the card details, or with `pin` for the PIN.
    fn start_session<'a>(
        &'a self,
        card_ref: &'a str,
        pin: bool,
        lifetime: Duration,
    ) -> Later<'a, Said<Session>>;
}

/// The verified facts of a person. Holds names, so it has no `Debug`.
#[derive(Clone)]
pub struct Person {
    /// Level of the party.
    pub level: u8,
    /// The verified name.
    pub name: String,
    /// The verified name in Latin letters, where the name has other letters.
    pub latin_name: Option<String>,
    /// Whether the person is a child, for whom only a guardian asks.
    pub child: bool,
}

/// What `parties` knows.
pub trait Parties: Send + Sync {
    /// The facts of a person.
    fn person(&self, party: PartyId) -> Later<'_, Option<Person>>;
    /// Whether this person may decide for that child now (`party.CheckRight`).
    fn is_guardian(&self, guardian: PartyId, child: PartyId) -> Later<'_, bool>;
    /// Whether this is a verified address of the person.
    fn verified_address<'a>(&'a self, party: PartyId, address: &'a str) -> Later<'a, bool>;
    /// Whether the person has an app that can confirm a payment now.
    fn has_app(&self, party: PartyId) -> Later<'_, bool>;
    /// Whether this is a branch of the institution.
    fn branch<'a>(&'a self, code: &'a str) -> Later<'a, bool>;
}

/// A card product of the institution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Product {
    /// Its code.
    pub code: String,
    /// Kind, as `wallet`.
    pub kind: String,
    /// Forms that are offered.
    pub forms: Vec<String>,
    /// Lowest level of the party.
    pub min_level: u8,
    /// Fee of a new card.
    pub fee: Option<Money>,
    /// Largest limits of a payment, a day and a month; none means no maximum of the card.
    pub maximum: [Option<i64>; 3],
    /// Switches of a new card: online, abroad, contactless, cash machine, magnetic stripe.
    pub switches: [bool; 5],
    /// Categories that a new card blocks.
    pub blocked_categories: Vec<String>,
    /// Whether a card is renewed before it expires.
    pub renews: bool,
}

/// Where the money of a card comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Funding {
    /// To whom it belongs.
    pub owner: PartyId,
    /// Its currency.
    pub currency: kit_money::Currency,
}

/// The offer of the institution.
pub trait Products: Send + Sync {
    /// All products.
    fn all(&self) -> Vec<Product>;
    /// The wallet or account behind a reference.
    fn funding<'a>(&'a self, reference: &'a str) -> Later<'a, Option<Funding>>;
}

/// Why `movement` does not reserve the money.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoMoney {
    /// Not enough money.
    Funds,
    /// A limit of the bank.
    BankLimit,
    /// Risk refuses, holds or wants a second person (`CRD-042`).
    Risk,
    /// Anything else.
    System,
}

/// A card payment that asks for money. Holds the name of a shop and a signed statement.
#[derive(Clone)]
pub struct Payment {
    /// The unique key: the ID of the authorisation.
    pub key: String,
    /// The card.
    pub card: CardId,
    /// Who pays.
    pub holder: PartyId,
    /// From where.
    pub funding: String,
    /// The amount in the card currency.
    pub amount: Money,
    /// `card_withdrawal` in place of `card_payment`.
    pub cash: bool,
    /// The signed statement `card` of the processor, which the guard checks.
    pub statement: String,
}

/// The answer to a payment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reserved {
    /// The money is held.
    Held(String),
    /// Nothing is held.
    Refused(NoMoney),
    /// Nothing is known.
    Unconfirmed,
}

/// The port to `movement`. This module books nothing itself. Every call may be repeated with
/// the same key and then has no further effect; `true` says that it is done.
pub trait Movements: Send + Sync {
    /// Quotes and submits a card payment.
    fn pay<'a>(&'a self, payment: &'a Payment) -> Later<'a, Reserved>;
    /// Releases whatever was reserved under this key, also what is still on its way.
    fn void<'a>(&'a self, key: &'a str) -> Later<'a, bool>;
    /// Releases a part of a hold.
    fn release<'a>(&'a self, movement: &'a str, amount: Money, key: &'a str) -> Later<'a, bool>;
    /// Reserves the fee of a card.
    fn reserve_fee<'a>(&'a self, card: CardId, from: &'a str, fee: Money) -> Later<'a, bool>;
    /// Books the reserved fee.
    fn book_fee(&self, card: CardId) -> Later<'_, bool>;
    /// Ends the reservation of the fee.
    fn release_fee(&self, card: CardId) -> Later<'_, bool>;
    /// Books money that is owed or given: a clearing, a debt recovery, a credit or a
    /// chargeback. It never refuses what is owed; what the payer does not have is answered
    /// as the shortfall. It takes only the own money of the holder, never held money and never
    /// below zero (`MOV-104`).
    fn book<'a>(&'a self, booking: &'a Booking) -> Later<'a, Booked>;
    /// Quotes `card_topup` and gives the fee; refused means that no outside card is taken.
    fn quote_topup<'a>(&'a self, wallet: &'a str, amount: Money) -> Later<'a, Said<Money>>;
    /// Asks the component of the processor whether the card of this top-up has paid.
    fn enquire_topup<'a>(&'a self, key: &'a str) -> Later<'a, Said<bool>>;
    /// Credits the wallet with `card_topup`; the same key credits once.
    fn credit_topup<'a>(
        &'a self,
        key: &'a str,
        wallet: &'a str,
        amount: Money,
        fee: Money,
    ) -> Later<'a, bool>;
    /// What is used of a credit of this person, in minor units; nothing means unknown.
    fn credit_used(&self, party: PartyId) -> Later<'_, Option<i64>>;
    /// `movement.ApproveOnlineCard`: the gate sends the approval to the processor, and only
    /// with a permit.
    fn approve_online<'a>(&'a self, order: &'a OnlineOrder) -> Later<'a, Said<()>>;
}

/// A mid rate that the institution publishes, for one unit of its base.
#[derive(Debug, Clone, Copy)]
pub struct MidRate(pub kit_money::Rate);

/// The published rates of the institution (`CRD-066`).
pub trait Rates: Send + Sync {
    /// Every rate that can be used now; nothing where nobody answers.
    fn mid_rates(&self) -> Later<'_, Option<Vec<MidRate>>>;
}

/// What staff must look at. The code holds no data.
pub trait Alerts: Send + Sync {
    /// Raises an alert about a card.
    fn raise(&self, code: &'static str, card: &str);
}

/// An order of cash for which an offer is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashAsk {
    /// The unique key: the same key gives the same offer.
    pub key: String,
    /// Who pays.
    pub wallet: String,
    /// The processor of the machines.
    pub partner: String,
    /// The cash.
    pub amount: Money,
}

/// The offer of `movement`, which the person submits with their approval.
#[derive(Clone)]
pub struct CashOffer {
    /// The quote as the interface shows it, with what the person confirms.
    pub quote: crate::CardCashQuote,
    /// The end of the order that stands in the content.
    pub ends: Instant,
}

/// How the money of an order stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CashHold {
    /// Not submitted, or not reserved yet.
    Waiting,
    /// Reserved by this movement.
    Held(String),
    /// Nothing is reserved and nothing can follow.
    Over,
}

/// The part of `movement` in cash with a code.
pub trait CashMoney: Send + Sync {
    /// Quotes `card_withdrawal` for the person whose call is served.
    fn quote_cash<'a>(&'a self, ask: &'a CashAsk) -> Later<'a, Said<CashOffer>>;
    /// What became of a quote; nothing where nobody knows.
    fn cash_hold<'a>(&'a self, quote: &'a str) -> Later<'a, Option<CashHold>>;
    /// Reports the cash that was given, which books it and frees the rest, or with nothing
    /// that none was given, which frees all. `true` says that it is taken; a repeat has no
    /// further effect.
    fn report_cash<'a>(
        &'a self,
        movement: &'a str,
        amount: Money,
        given: Option<Money>,
    ) -> Later<'a, bool>;
}

pub use crate::settings::{CashSettings, Configuration, Settings};

/// An online payment that the holder has approved, with exactly what was shown.
#[derive(Clone)]
pub struct OnlineOrder {
    /// The unique key: the ID of the approval.
    pub key: String,
    /// The card.
    pub card: CardId,
    /// Who approved.
    pub holder: PartyId,
    /// The reference of the approval at the processor.
    pub approval_ref: String,
    /// The amount that was shown.
    pub amount: Money,
    /// The shop that was shown.
    pub merchant_ref: String,
    /// The signed statement of the processor.
    pub statement: String,
}

/// A dispute as it is filed with the processor.
#[derive(Debug, Clone)]
pub struct Filing {
    /// The unique key: the ID of the dispute.
    pub key: String,
    /// The card at the processor.
    pub card_ref: String,
    /// The cleared payment, by its reference at the processor.
    pub clearing: String,
    /// The disputed amount.
    pub amount: Money,
    /// The reason.
    pub reason: String,
    /// The answers, as codes.
    pub answers: Vec<String>,
    /// The documents, as references.
    pub evidence: Vec<String>,
}

/// What the processor says about a filed dispute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filed {
    /// Its reference.
    pub reference: String,
    /// The deadline of the scheme, if it has named one.
    pub deadline: Option<Instant>,
    /// Whether the documents went with it. If not, staff hand them in.
    pub complete: bool,
}

/// What a booking is, by its movement type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookKind {
    /// `card_payment` or `card_withdrawal`, as cleared by the processor.
    Clearing,
    /// `debt_recovery`: takes what there is, up to the amount.
    DebtRecovery,
    /// `dispute_credit`.
    DisputeCredit,
    /// `dispute_credit_back`.
    DisputeCreditBack,
    /// `chargeback`; its movement is the credit that it stands against, if there is one.
    Chargeback,
}

/// One booking. Its key makes it happen once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Booking {
    /// The unique key.
    pub key: String,
    /// The movement type.
    pub kind: BookKind,
    /// The card.
    pub card: CardId,
    /// Who pays or gets.
    pub holder: PartyId,
    /// The wallet or account.
    pub funding: String,
    /// The amount in the card currency.
    pub amount: Money,
    /// `card_withdrawal` in place of `card_payment`.
    pub cash: bool,
    /// The movement that this captures or is linked to.
    pub movement: Option<String>,
    /// The key of the hold to capture; none books anew.
    pub hold: Option<String>,
}

/// The answer to a booking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Booked {
    /// It is booked. The shortfall is the part, in minor units, that the payer did not have.
    Done {
        /// The movement.
        movement: String,
        /// Between zero and the amount.
        shortfall: i64,
    },
    /// Nothing is known.
    Unconfirmed,
}
