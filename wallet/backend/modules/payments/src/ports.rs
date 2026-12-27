// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs of the other parts. Nothing that comes back is taken on trust, and no
//! type that holds a name, a number or a token can be printed.

use core::future::Future;
use core::time::Duration;

use kit_contract::{Admitted, Declared, Halted};
use kit_money::{Currency, Money};

use crate::{PaymentBiller, PaymentDeduction, PaymentQuote, PaymentSource};

/// The other part gave no usable answer.
#[derive(Clone, Copy, Debug)]
pub struct Down;

/// The answer of another part.
pub type Answered<T> = Result<T, Down>;

/// A biller as a connector lists it or a document of the institution describes it.
#[derive(Clone)]
pub struct ImportedBiller {
    /// The code of the supplier or of the document.
    pub external_code: String,
    /// The rule that `pricing` reads.
    pub fee_rule_ref: Option<String>,
    /// The currency of its amounts.
    pub currency: Currency,
    /// What customers see; ID, source and state are set by this module.
    pub shown: PaymentBiller,
}

/// A bundle or fixed item of a biller.
#[derive(Clone)]
pub struct ImportedProduct {
    /// The external code of its biller.
    pub biller_code: String,
    /// Its own code.
    pub product_id: String,
    /// The name in each language, as `language` and text.
    pub names: Vec<(String, String)>,
    /// Its price.
    pub price: Money,
    /// How long it lasts, such as `30 d`.
    pub validity: Option<String>,
}

/// The holder of a reference.
#[derive(Clone)]
pub struct Holder {
    /// The reference that was asked for.
    pub reference: String,
    /// The name of the holder, where the biller tells it.
    pub name: Option<String>,
}

/// An open bill.
#[derive(Clone)]
pub struct Bill {
    /// The reference that was asked for.
    pub reference: String,
    /// The number of the bill, where the biller has numbers.
    pub bill_no: Option<String>,
    /// What is due.
    pub amount_due: Money,
    /// When, as `YYYY-MM-DD`.
    pub due_date: Option<String>,
}

/// The answer to a reading of a bill.
#[derive(Clone)]
pub enum BillFound {
    /// The biller does not know the reference.
    Unknown,
    /// Nothing is open.
    NothingDue,
    /// An open bill.
    Due(Bill),
}

/// The operator of a phone number.
#[derive(Clone)]
pub struct Operator {
    /// The number that was asked for.
    pub number: String,
    /// The external code of the operator in the catalogue.
    pub code: String,
}

/// The token of a prepaid purchase.
#[derive(Clone)]
pub struct IssuedToken {
    /// The token itself.
    pub token: String,
    /// How many units, and of what.
    pub units: Option<(String, String)>,
    /// What was taken for debts and tax.
    pub deductions: Vec<PaymentDeduction>,
}

/// What a biller says about a payment.
#[derive(Clone)]
pub struct BillerPayment {
    /// The movement that was asked for.
    pub movement_id: String,
    /// The reference of the biller.
    pub biller_ref: Option<String>,
    /// The receipt number of the authority.
    pub official_receipt_no: Option<String>,
    /// The token, where one is made.
    pub token: Option<IssuedToken>,
}

/// The billers, through their connectors.
pub trait Billers: Send + Sync {
    /// `biller.ListBillers`.
    fn list_billers(&self) -> impl Future<Output = Answered<Vec<ImportedBiller>>> + Send;
    /// `biller.ListProducts`.
    fn list_products(&self) -> impl Future<Output = Answered<Vec<ImportedProduct>>> + Send;
    /// `biller.ValidateReference`; nothing for a reference that the biller does not know.
    fn validate_reference(
        &self,
        biller: &str,
        reference: &str,
    ) -> impl Future<Output = Answered<Option<Holder>>> + Send;
    /// `biller.GetBill`.
    fn get_bill(
        &self,
        biller: &str,
        reference: &str,
    ) -> impl Future<Output = Answered<BillFound>> + Send;
    /// `biller.ValidateReference` of a phone number: the operator that serves it.
    fn operator_of(&self, number: &str) -> impl Future<Output = Answered<Option<Operator>>> + Send;
    /// `biller.GetPayment` of a movement.
    fn get_payment(
        &self,
        movement_id: &str,
    ) -> impl Future<Output = Answered<Option<BillerPayment>>> + Send;
}

/// What `movement.Quote` is asked for. A payment goes to a biller, from the source of the
/// customer, with the amount mode `send`.
#[derive(Clone, PartialEq, Eq)]
pub struct QuoteAsk {
    /// `bill_payment`, `prepaid_purchase` or `airtime_purchase`.
    pub movement_type: &'static str,
    /// From.
    pub source: PaymentSource,
    /// The destination: a `bil_` ID.
    pub biller_id: String,
    /// The `xac_` reference of the number or customer reference.
    pub target_ref: String,
    /// The purchase, as the structured reference of the movement.
    pub purchase_id: String,
    /// The amount that is sent, the tip included.
    pub amount: Money,
    /// The part of it that is a tip, shown apart.
    pub tip: Option<Money>,
    /// For `merchant_payment`: where in the merchant; the destination is the `mer_` ID.
    pub shop: Option<ShopRef>,
}

/// The place of a shop payment.
#[derive(Clone, PartialEq, Eq)]
pub struct ShopRef {
    /// The `sto_` ID.
    pub shop_id: String,
    /// The `til_` ID, where the code is of a till.
    pub till_id: Option<String>,
    /// The `qrc_`, `lnk_` or `til_` ID of what was resolved.
    pub code_id: String,
}

/// What a code leads to, as `merchant.ResolveCode` answers it (PMT-060).
#[derive(Clone)]
pub struct Shop {
    /// The `mer_` ID.
    pub merchant_id: String,
    /// The place.
    pub place: ShopRef,
    /// The registered name that customers see.
    pub name: String,
    /// The name written inside the code, where there is one.
    pub name_in_code: Option<String>,
    /// The category.
    pub category: String,
    /// The name of the branch.
    pub shop_name: Option<String>,
    /// Whether the merchant is verified.
    pub verified: bool,
    /// How long the merchant is registered, in days.
    pub age_days: u32,
    /// The currency of the merchant.
    pub currency: Currency,
    /// The amount that the code fixes.
    pub fixed: Option<Money>,
    /// Whether the code is paid once only.
    pub single_use: bool,
    /// Whether the merchant takes tips.
    pub tips: bool,
}

/// The answer to a code, a till number or a link.
#[derive(Clone)]
pub enum Resolved {
    /// A shop that may be paid.
    Shop(Box<Shop>),
    /// The receive code of a person.
    Person,
    /// Expired, paid, unknown, or its merchant or shop is not active.
    NotPayable,
    /// Another scheme.
    NotSupported,
}

/// The module `merchants`.
pub trait Merchants: Send + Sync {
    /// `merchant.ResolveCode`.
    fn resolve_code(&self, code: &str) -> impl Future<Output = Answered<Resolved>> + Send;
}

/// What `movement` answered.
pub struct Quoted {
    /// The source of the quote.
    pub source: PaymentSource,
    /// The biller or merchant of its destination.
    pub biller_id: String,
    /// The place in the merchant, for a shop.
    pub shop: Option<ShopRef>,
    /// The tip that the quote shows apart.
    pub tip: Option<Money>,
    /// The quote as it goes to the customer.
    pub quote: PaymentQuote,
}

/// Where the movement of a quote stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MovementNews {
    /// It exists and is not final, or its result is not known.
    Started,
    /// Final, the money moved.
    Completed,
    /// Final, refused by the institution.
    Refused,
    /// Final, it could not be carried out.
    Failed,
    /// Final, cancelled.
    Cancelled,
    /// Final, its time ran out.
    Expired,
}

/// The answer of `movement.GetState` by quote.
#[derive(Clone)]
pub struct Standing {
    /// The movement and where it stands, if there is one.
    pub movement: Option<(String, MovementNews)>,
    /// Whether a movement can still follow.
    pub may_follow: bool,
}

/// `movement`. The same key with the same ask gives the same quote.
pub trait Payments: Send + Sync {
    /// `movement.Quote` for the person of this call.
    fn quote<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        key: [u8; 16],
        ask: &QuoteAsk,
    ) -> impl Future<Output = Result<Quoted, Halted>> + Send;
    /// `movement.GetState` by quote.
    fn standing(&self, quote_id: &str) -> impl Future<Output = Answered<Standing>> + Send;
}

/// The terms of the mandate of an automatic payment, for `movement.PutMandate`. The person
/// has to have confirmed exactly these: an adapter whose confirmation does not cover source,
/// biller, reference and limit refuses (PMT-042).
#[derive(Clone, PartialEq, Eq)]
pub struct AutoTerms {
    /// From.
    pub source: PaymentSource,
    /// The biller that is paid.
    pub biller_id: String,
    /// The `xac_` reference that is paid.
    pub reference_ref: String,
    /// The most that one run may pay.
    pub most: Money,
    /// The mandate that ends with the new one.
    pub replaces: Option<String>,
}

/// What `movement.PutMandate` answered.
#[derive(Clone)]
pub struct Mandated {
    /// The ID that the person confirmed.
    pub mandate_id: String,
    /// Whose mandate it is.
    pub party_id: String,
    /// The module that owns it.
    pub owner: String,
    /// The terms as `movement` took them.
    pub terms: AutoTerms,
}

/// One attempt of an automatic run.
#[derive(Clone, PartialEq, Eq)]
pub struct RunAsk {
    /// The payer.
    pub party_id: String,
    /// The mandate that allows it.
    pub mandate_id: String,
    /// The number of the run under the mandate.
    pub execution: u32,
    /// What is paid.
    pub quote: QuoteAsk,
}

/// Why a run got no quote.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunRefusal {
    /// Missing funds.
    Unfunded,
    /// Any other refusal.
    Refused,
    /// No usable answer: the same attempt is asked again.
    NoAnswer,
}

/// What `movement.Submit` of a run answered. The movement itself is asked for by its quote.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunSent {
    /// A movement exists.
    Taken,
    /// Refused for missing funds.
    Unfunded,
    /// Refused for another reason.
    Refused,
    /// Whether it was taken is not known.
    Unknown,
}

/// `movement`, for mandates and their executions. The same key with the same ask gives the
/// same answer.
pub trait Mandates: Send + Sync {
    /// `movement.PutMandate` with the confirmation that this call of the person carries.
    fn put_mandate<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        terms: &AutoTerms,
    ) -> impl Future<Output = Result<Mandated, Halted>> + Send;
    /// Whether the mandate is in force.
    fn mandate_active(&self, mandate_id: &str) -> impl Future<Output = Answered<bool>> + Send;
    /// `movement.EndMandate`.
    fn end_mandate(&self, mandate_id: &str) -> impl Future<Output = Answered<()>> + Send;
    /// `movement.Quote` of one execution.
    fn quote_run(
        &self,
        key: [u8; 16],
        ask: &RunAsk,
    ) -> impl Future<Output = Result<Quoted, RunRefusal>> + Send;
    /// `movement.Submit` with the mandate as proof.
    fn submit_run(
        &self,
        key: [u8; 16],
        ask: &RunAsk,
        quote_id: &str,
    ) -> impl Future<Output = RunSent> + Send;
}

/// What direct debits need of `party`, `movement` and the network.
pub trait Debits: Send + Sync {
    /// The party that holds this account.
    fn holder(&self, account: &str) -> impl Future<Output = Answered<Option<String>>> + Send;
    /// The available money of the party in this currency, in minor units.
    fn available(&self, party: &str, currency: &str) -> impl Future<Output = Answered<i64>> + Send;
    /// `movement.PutMandate` for a payee, with the confirmation that this call carries.
    fn put_debit_mandate<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        terms: &DebitTerms,
    ) -> impl Future<Output = Result<DebitMandated, Halted>> + Send;
    /// One `network_debit` movement; the same key moves money once.
    fn execute_debit(
        &self,
        key: [u8; 16],
        order: &DebitOrder,
    ) -> impl Future<Output = DebitSent> + Send;
    /// The `return` of an executed debit, complete; its `mov_` ID. The same key returns once.
    fn give_back(
        &self,
        key: [u8; 16],
        movement_id: &str,
        amount: Money,
    ) -> impl Future<Output = Answered<String>> + Send;
    /// Refuses the debit at the network with its code.
    fn refuse_at_network(
        &self,
        external_ref: &str,
        reason: &str,
        key: [u8; 16],
    ) -> impl Future<Output = Answered<()>> + Send;
}

/// What a customer confirms for a payee.
pub struct DebitTerms {
    /// The ID that the person confirms.
    pub mandate_id: String,
    /// Who confirms.
    pub party_id: String,
    /// The `nte_` reference of the name of the payee.
    pub payee_name_ref: String,
    /// The largest amount of one debit.
    pub most: Money,
    /// `day`, `week`, `month` or `year`: one debit in each.
    pub rhythm: String,
    /// The last day, where there is one.
    pub ends: Option<String>,
}

/// The mandate as `movement` took it.
pub struct DebitMandated {
    /// The ID that the person confirmed.
    pub mandate_id: String,
    /// Whose mandate it is.
    pub party_id: String,
    /// The module that owns it.
    pub owner: String,
}

/// One debit for the books.
pub struct DebitOrder {
    /// The debit, as the structured reference of the movement.
    pub debit_id: String,
    /// Whose account is charged.
    pub party_id: String,
    /// The mandate, in the proof class `mandate`; none in the class `debit`.
    pub mandate_id: Option<String>,
    /// The network's mandate reference.
    pub mandate_ref: String,
    /// What is charged.
    pub amount: Money,
}

/// What became of the submission of a debit.
pub enum DebitSent {
    /// This movement exists.
    Taken(String),
    /// Refused for missing funds.
    Unfunded,
    /// Refused for another reason.
    Refused,
    /// Whether it was taken is not known.
    Unknown,
}

/// What a customer is told about a debit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DebitNews {
    /// A payee asks: confirm the mandate, or it is refused on its day.
    Confirm,
    /// A debit is coming.
    Coming,
    /// The announced sum is above the balance.
    Missing,
    /// Executed, with the ways to block the payee and to take it back.
    Executed,
    /// Refused.
    Refused,
}

/// `wallets`, `accounts` and `parties`: where money comes from, and the private values.
pub trait Parties: Send + Sync {
    /// The currency of a source of this party; nothing for a source of another one.
    fn source_currency(
        &self,
        party: &str,
        source: &PaymentSource,
    ) -> impl Future<Output = Answered<Option<Currency>>> + Send;
    /// Whether the party is in the state `active` now.
    fn active(&self, party: &str) -> impl Future<Output = Answered<bool>> + Send;
    /// The verified phone numbers of the party, with the country code.
    fn phones(&self, party: &str) -> impl Future<Output = Answered<Vec<String>>> + Send;
    /// Stores a number or reference in the vault; the `xac_` reference.
    fn put_reference(
        &self,
        party: &str,
        value: &str,
        key: [u8; 16],
    ) -> impl Future<Output = Answered<String>> + Send;
    /// The value behind an `xac_` reference.
    fn reference(&self, reference: &str) -> impl Future<Output = Answered<Option<String>>> + Send;
    /// `party.PutNote`; the `nte_` reference.
    fn put_note(
        &self,
        party: &str,
        text: &str,
        key: [u8; 16],
    ) -> impl Future<Output = Answered<String>> + Send;
    /// The texts behind `nte_` references, in the same order.
    fn notes(
        &self,
        references: &[&str],
    ) -> impl Future<Output = Answered<Vec<Option<String>>>> + Send;
}

/// `message`. The same key sends once.
pub trait Messages: Send + Sync {
    /// The token in the inbox and by SMS to this number.
    fn send_token(
        &self,
        party: &str,
        number: &str,
        purchase_id: &str,
        token: &str,
        key: [u8; 16],
    ) -> impl Future<Output = Answered<()>> + Send;
    /// Tells the customer about a debit; the payee is named by its `nte_` reference.
    fn debit_news(
        &self,
        party: &str,
        news: DebitNews,
        payee_name_ref: &str,
        amount: Money,
        day: &str,
        key: [u8; 16],
    ) -> impl Future<Output = Answered<()>> + Send;
    /// Tells the customer by message what became of a payment made over USSD.
    fn payment_result(
        &self,
        party: &str,
        purchase_id: &str,
        paid: bool,
        key: [u8; 16],
    ) -> impl Future<Output = Answered<()>> + Send;
    /// Tells the customer that the token is late.
    fn token_late(
        &self,
        party: &str,
        purchase_id: &str,
        key: [u8; 16],
    ) -> impl Future<Output = Answered<()>> + Send;
}

/// The settings of the module as they count now (§9).
#[derive(Clone)]
pub struct Rules {
    /// `debits.allowed` of the pack together with the feature `direct_debit`.
    pub debits_allowed: bool,
    /// `debits.withoutConfirmation`.
    pub debits_without_confirmation: bool,
    /// `debits.refundDays`.
    pub debit_refund_days: u16,
    /// `debits.unauthorisedMonths`.
    pub debit_unauthorised_months: u16,
    /// `payment.debitMax`, in minor units, for one debit and for one day.
    pub debit_max: i64,
    /// `payment.debitNotice` in calendar days.
    pub debit_notice_days: u16,
    /// `payment.catalogueRefresh`.
    pub catalogue_refresh: Duration,
    /// `payment.catalogueMaxRemoval`, in percent.
    pub catalogue_max_removal: u32,
    /// `payment.lookupTimeout`.
    pub lookup_timeout: Duration,
    /// `payment.lookupLimit` for an hour.
    pub lookups_per_hour: u32,
    /// `payment.billLifetime`.
    pub bill_lifetime: Duration,
    /// `payment.billerFailureShare`, in percent.
    pub failure_share: u32,
    /// `payment.billerMinimumSample`.
    pub minimum_sample: u32,
    /// `payment.billerWindow`.
    pub biller_window: Duration,
    /// The listed intervals of `payment.tokenRetrySchedule`.
    pub token_retries: Vec<Duration>,
    /// The interval after the listed ones.
    pub token_then: Duration,
    /// `payment.tokenAlertAge`.
    pub token_alert_age: Duration,
    /// `payment.tokenRetention`.
    pub token_retention: Duration,
    /// `payment.tokenResendLimit`.
    pub resends_per_day: u32,
    /// `payment.reminderLead`, in days.
    pub reminder_lead_days: u32,
    /// `payment.favouritesMax`.
    pub favourites_max: u32,
    /// `payment.savedListMax`.
    pub saved_list_max: u32,
    /// `payment.favouriteListMax`.
    pub favourite_list_max: u32,
    /// `payment.tokenMissingRetry`.
    pub token_missing_retry: Duration,
    /// `payment.autoPayNotice`, in days.
    pub auto_pay_notice_days: u32,
    /// `payment.autoPayTime`, in minutes after local midnight.
    pub auto_pay_minute: u32,
    /// `payment.autoPayRetryTimes`, in minutes after local midnight.
    pub auto_pay_retry_minutes: Vec<u32>,
    /// `payment.autoPayPauseAfter`.
    pub auto_pay_pause_after: u32,
    /// The local time of the institution, in minutes after midnight.
    pub minute_of_day: u32,
    /// `payment.newMerchantAge`, in days.
    pub new_merchant_age_days: u32,
    /// `payment.tipMax`, in percent of the price.
    pub tip_max_percent: u32,
    /// The day of the institution, `YYYY-MM-DD`.
    pub today: String,
    /// The languages that every document of a biller has.
    pub languages: Vec<String>,
}

fn held(value: Duration, least: u64, most: u64) -> Duration {
    value.clamp(Duration::from_secs(least), Duration::from_secs(most))
}

const DAY: u64 = 86_400;

impl Rules {
    /// The values held inside the bounds of the document.
    #[must_use]
    pub fn bounded(mut self) -> Self {
        self.catalogue_refresh = held(self.catalogue_refresh, 3_600, 168 * 3_600);
        self.catalogue_max_removal = self.catalogue_max_removal.clamp(1, 100);
        self.lookup_timeout = held(self.lookup_timeout, 2, 30);
        self.lookups_per_hour = self.lookups_per_hour.clamp(5, 300);
        self.bill_lifetime = held(self.bill_lifetime, 60, 3_600);
        self.failure_share = self.failure_share.clamp(1, 90);
        self.minimum_sample = self.minimum_sample.clamp(5, 1_000);
        self.biller_window = held(self.biller_window, 600, DAY);
        if let Some(first) = self.token_retries.first_mut() {
            *first = held(*first, 1, 60);
        }
        self.token_then = held(self.token_then, 60, DAY);
        self.token_alert_age = held(self.token_alert_age, 300, DAY);
        self.token_retention = held(self.token_retention, 90 * DAY, 3_650 * DAY);
        self.resends_per_day = self.resends_per_day.clamp(1, 20);
        self.reminder_lead_days = self.reminder_lead_days.clamp(1, 14);
        self.favourites_max = self.favourites_max.clamp(1, 100);
        self.saved_list_max = self.saved_list_max.clamp(1, 1_000);
        self.favourite_list_max = self.favourite_list_max.clamp(1, 100);
        self.auto_pay_notice_days = self.auto_pay_notice_days.clamp(1, 7);
        self.auto_pay_minute = self.auto_pay_minute.min(1_439);
        let after = self.auto_pay_minute;
        let times = &mut self.auto_pay_retry_minutes;
        times.retain(|minute| *minute > after && *minute <= 1_439);
        times.sort_unstable();
        times.dedup();
        times.truncate(5);
        self.auto_pay_pause_after = self.auto_pay_pause_after.clamp(1, 10);
        self.new_merchant_age_days = self.new_merchant_age_days.clamp(1, 365);
        self.tip_max_percent = self.tip_max_percent.min(100);
        self.token_missing_retry = held(self.token_missing_retry, 3_600, 7 * DAY);
        self
    }
}

/// `configuration`.
pub trait Settings: Send + Sync {
    /// The settings that count now.
    fn rules(&self) -> Rules;
    /// The published documents of the billers of the institution.
    fn own_billers(&self) -> impl Future<Output = Answered<Vec<ImportedBiller>>> + Send;
}

/// What staff is told.
pub trait Staff: Send + Sync {
    /// Raises an alert with a code; it holds no data of a person.
    fn alert(&self, code: &'static str) -> impl Future<Output = ()> + Send;
}

/// Everything around the module.
pub trait Outside:
    Billers + Merchants + Payments + Mandates + Debits + Parties + Messages + Settings + Staff
{
}

impl<T> Outside for T where
    T: Billers + Merchants + Payments + Mandates + Debits + Parties + Messages + Settings + Staff
{
}
