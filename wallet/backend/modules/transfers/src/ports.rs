// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs of the other parts. Nothing that comes back is taken on trust, and no
//! type that holds a name or a number can be printed.

use core::future::Future;
use core::time::Duration;

use kit_contract::{Admitted, Halted, Names};
use kit_money::{Currency, Money};

use crate::{Acting, Calendar, Mandates, Remittances, TransferFindable, TransferQuote, op};

/// The other part gave no usable answer.
#[derive(Clone, Copy, Debug)]
pub struct Down;

/// The answer of another part.
pub type Answered<T> = Result<T, Down>;

/// An account outside, as the sender typed it or as the vault holds it.
#[derive(Clone, PartialEq, Eq)]
pub struct BankAccount {
    /// The code of the bank.
    pub bank_code: String,
    /// The account number.
    pub number: String,
}

/// A wallet of a customer.
#[derive(Clone)]
pub struct Wallet {
    /// `wal_` ID.
    pub wallet_id: String,
    /// The party that owns it.
    pub owner: String,
    /// Its number.
    pub number: String,
    /// Its currency.
    pub currency: Currency,
    /// Whether it may receive now.
    pub may_receive: bool,
}

/// A customer of the institution.
#[derive(Clone)]
pub struct Person {
    /// `pty_` ID.
    pub party_id: String,
    /// The registered name, for the masked form only.
    pub name: String,
    /// The verified phone numbers, with the country code.
    pub phones: Vec<String>,
    /// The wallet that receives.
    pub wallet: Option<Wallet>,
}

/// A linked account of the core.
#[derive(Clone, Copy)]
pub struct LinkedAccount {
    /// Its currency.
    pub currency: Currency,
    /// Whether the customer may debit it.
    pub may_debit: bool,
}

/// A bank of the list of participants.
#[derive(Clone)]
pub struct Bank {
    /// The smallest and largest amount of the instant network, where the bank is on it.
    pub instant: Option<(Money, Money)>,
    /// The day of the next batch, `YYYY-MM-DD`; nothing where no batch goes.
    pub next_batch: Option<String>,
}

/// The answer of a name comparison.
pub enum Checked {
    /// The same name; the name of the other side where it was told.
    Match(Option<String>),
    /// Nearly the same; the right name.
    CloseMatch(String),
    /// Not the same.
    NoMatch(Option<String>),
    /// No check is offered.
    NotOffered,
    /// No answer in time.
    NoAnswer,
}

/// What the register of reported accounts says (TRF-084).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reported {
    /// The country has no such register.
    NoRegister,
    /// The register has no entry, which says no more than that.
    NoEntry,
    /// Somebody has reported the account, and nobody has decided yet.
    Suspected,
    /// The account was used for fraud.
    Confirmed,
}

/// What a scanned code stands for.
pub enum CodeTarget {
    /// A wallet number.
    Wallet(String),
    /// A phone number.
    Phone(String),
    /// A bank account of the national format.
    Account(BankAccount),
}

/// `parties`: people, outside accounts and private texts.
pub trait Parties: Send + Sync {
    /// The customer with this verified phone number.
    fn by_phone(&self, phone: &str) -> impl Future<Output = Answered<Option<Person>>> + Send;
    /// The customer with this ID.
    fn person(&self, party: &str) -> impl Future<Output = Answered<Option<Person>>> + Send;
    /// Compares a name with the registered one.
    fn compare_name(
        &self,
        party: &str,
        name: &str,
    ) -> impl Future<Output = Answered<Checked>> + Send;
    /// `party.PutExternalAccount`; the `xac_` reference.
    fn put_external_account(
        &self,
        owner: &str,
        account: &BankAccount,
        key: [u8; 16],
    ) -> impl Future<Output = Answered<String>> + Send;
    /// Keeps a phone number that has no wallet; the `xac_` reference.
    fn put_phone(
        &self,
        owner: &str,
        phone: &str,
        key: [u8; 16],
    ) -> impl Future<Output = Answered<String>> + Send;
    /// The account behind a reference.
    fn external_account(
        &self,
        reference: &str,
    ) -> impl Future<Output = Answered<Option<BankAccount>>> + Send;
    /// `party.PutNote`; the `nte_` reference.
    fn put_note(
        &self,
        owner: &str,
        text: &str,
        key: [u8; 16],
    ) -> impl Future<Output = Answered<String>> + Send;
    /// The texts behind references, in the same order.
    fn notes(
        &self,
        references: &[&str],
    ) -> impl Future<Output = Answered<Vec<Option<String>>>> + Send;
}

/// `wallets` and `accounts`.
pub trait Wallets: Send + Sync {
    /// The wallet with this number.
    fn by_number(&self, number: &str) -> impl Future<Output = Answered<Option<Wallet>>> + Send;
    /// The wallet with this ID.
    fn by_id(&self, wallet: &str) -> impl Future<Output = Answered<Option<Wallet>>> + Send;
    /// A linked account of this party.
    fn linked_account(
        &self,
        party: &str,
        account: &str,
    ) -> impl Future<Output = Answered<Option<LinkedAccount>>> + Send;
}

/// `payment_network` and the rules of the country.
pub trait Network: Send + Sync {
    /// `payment_network.RequestReturn`, once for a recall however often it is asked. Whether
    /// the network took the request.
    fn request_return(
        &self,
        recall_id: &str,
        movement_id: &str,
        reason: &str,
    ) -> impl Future<Output = Answered<bool>> + Send;
    /// The account that the national alias service holds for a phone number.
    fn resolve_alias(
        &self,
        phone: &str,
    ) -> impl Future<Output = Answered<Option<BankAccount>>> + Send;
    /// The bank, if it is a participant.
    fn bank(&self, code: &str) -> impl Future<Output = Answered<Option<Bank>>> + Send;
    /// Whether the number passes the check-digit rule of its country.
    fn account_fits(&self, account: &BankAccount) -> impl Future<Output = Answered<bool>> + Send;
    /// `CheckPayee`.
    fn check_payee(
        &self,
        account: &BankAccount,
        name: Option<&str>,
    ) -> impl Future<Output = Answered<Checked>> + Send;
    /// `registry.LookUpReported`, where `networks.fraudRegister` names a register.
    fn reported(&self, account: &BankAccount) -> impl Future<Output = Answered<Reported>> + Send;
    /// Reads an own receive code or the national format; nothing else.
    fn read_code(&self, code: &str) -> impl Future<Output = Answered<Option<CodeTarget>>> + Send;
}

/// One side of a payment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    /// `wallet`, `account` or `bank_account`.
    pub kind: String,
    /// The ID of the wallet, linked account or `xac_` reference.
    pub reference: String,
}

/// What `movement.Quote` is asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuoteAsk {
    /// The movement type.
    pub movement_type: String,
    /// From.
    pub source: Endpoint,
    /// To.
    pub destination: Endpoint,
    /// The amount that is sent.
    pub amount: Money,
    /// The reference of the network, where the payment answers its request (`TRF-066`).
    pub network_reference: Option<String>,
    /// Whether the money stays with the customer or goes back to whom it belongs: terms that
    /// were not accepted never stop it (`CNS-031`).
    pub own: bool,
    /// The outlet at which the sender pays in cash, with its float as source.
    pub counter: Option<Seat>,
}

pub use crate::outlet::{Outlets, Seat, ServeAsk, Served};

/// What `movement` answered.
pub struct Quoted {
    /// The source of the quote.
    pub source: Endpoint,
    /// Its destination.
    pub destination: Endpoint,
    /// The quote as it goes to the customer.
    pub quote: TransferQuote,
}

/// The credit that a returned transfer abroad asks for.
pub struct ReturnCredit {
    /// The movement that sent the money, once per which the credit is made.
    pub original: String,
    /// Who sent it.
    pub party: String,
    /// What was sent.
    pub sent: Money,
    /// What the receiver was to get.
    pub received: Money,
    /// Whether the stored rule is `original`; else the current rate counts.
    pub at_original_rate: bool,
}

/// The credit that `movement` booked.
pub struct Credited {
    /// The movement of type `return`.
    pub movement_id: String,
    /// The movement that it gives back.
    pub original: String,
    /// Who got the money.
    pub party: String,
    /// What was credited, in the currency that was sent.
    pub amount: Money,
}

/// `movement`. The same key with the same ask gives the same quote.
pub trait Payments: Send + Sync {
    /// `movement`, type `return`: gives the money back to the source of `original`. However
    /// often it is asked, one credit is booked and the same answer given. Nothing where
    /// `movement` does not book it now.
    fn credit_return(
        &self,
        ask: &ReturnCredit,
    ) -> impl Future<Output = Answered<Option<Credited>>> + Send;
    /// `movement.Quote` for the person of this call.
    fn quote(
        &self,
        admitted: &Admitted<op::Prepare>,
        key: [u8; 16],
        ask: &QuoteAsk,
    ) -> impl Future<Output = Result<Quoted, Halted>> + Send;
    /// The same for a payer who answers a request with `pay`.
    fn quote_answer(
        &self,
        admitted: &Admitted<op::AnswerRequest>,
        key: [u8; 16],
        ask: &QuoteAsk,
    ) -> impl Future<Output = Result<Quoted, Halted>> + Send;
    /// The same for a receiver who accepts a recall.
    fn quote_return(
        &self,
        admitted: &Admitted<op::AnswerRecall>,
        key: [u8; 16],
        ask: &QuoteAsk,
    ) -> impl Future<Output = Result<Quoted, Halted>> + Send;
}

/// The settings of the module as they count now.
#[derive(Clone, Copy)]
pub struct Rules {
    /// `transfer.checkMaxAge`.
    pub check_max_age: Duration,
    /// `transfer.checkTimeout`.
    pub check_timeout: Duration,
    /// Whether `transfer.checkOnTimeout` is `stop`.
    pub stop_on_timeout: bool,
    /// `transfer.lookupLimit` for an hour.
    pub lookups_per_hour: u32,
    /// `transfer.lookupLimit` for a day.
    pub lookups_per_day: u32,
    /// The ways beside a phone number that the institution offers (`config.features`), for the
    /// answer about a number that cannot be reached: `wallet_number`, `bank_account`, `code`
    /// and `claim_transfer`.
    pub ways: Names,
    /// `transfer.findableDefault`.
    pub findable_default: TransferFindable,
    /// `transfer.scheduleRunTime`, in minutes after midnight.
    pub run_minute: u32,
    /// `transfer.scheduleRetryTimes`, in minutes after midnight.
    pub retry_minutes: [Option<u32>; 5],
    /// `transfer.schedulePauseAfter`.
    pub pause_after: u32,
    /// `transfer.previewCount`.
    pub preview_count: u32,
    /// How long a task holds a run before another one may take it over.
    pub run_lease: Duration,
    /// `transfer.requestLifetime`.
    pub request_lifetime: Duration,
    /// `transfer.requestsPerDay`.
    pub requests_per_day: u32,
    /// `transfer.requestsPerReceiver`.
    pub requests_per_receiver: u32,
    /// `transfer.recallWindow`.
    pub recall_window: Duration,
    /// `transfer.recallAnswerTime`.
    pub recall_answer_time: Duration,
    /// `transfer.claimLifetime`.
    pub claim_lifetime: Duration,
    /// Whether `transfer.remitReturnRate` is `original`.
    pub return_at_original_rate: bool,
}

/// `configuration`.
pub trait Settings: Send + Sync {
    /// The settings that count now.
    fn rules(&self) -> Rules;
    /// Which data of payer and payee the law asks for (`transfers.partyData`), with the currency
    /// in which its amounts are given.
    fn party_data(&self) -> (Currency, Vec<crate::PartyData>);
}

/// Everything around the module.
pub trait Outside:
    Acting
    + Outlets
    + Parties
    + Wallets
    + Network
    + Payments
    + Settings
    + Mandates
    + Calendar
    + Remittances
{
}

impl<T> Outside for T where
    T: Acting
        + Outlets
        + Parties
        + Wallets
        + Network
        + Payments
        + Settings
        + Mandates
        + Calendar
        + Remittances
{
}
