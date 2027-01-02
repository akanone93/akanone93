// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs from others. No answer is never a yes.

use core::future::Future;

use kit_contract::FilePart;
use kit_ids::{
    ApplicationId, Instant, MerchantId, MovementId, PartyId, QuoteId, SettlementBatchId, StaffId,
    WalletId,
};

use kit_money::Money;

use crate::Values;

/// Another module or connector gave no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unanswered;

/// An answer, or none.
pub type Answer<T> = Result<T, Unanswered>;

/// An application of `onboarding` for a merchant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Application {
    /// Whose it is.
    pub party: PartyId,
    /// It is of the kind `merchant` and not at an end without success.
    pub for_merchant: bool,
}

/// Money of a merchant, in minor units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Funds {
    /// Not yet settled, `2210`.
    pub unsettled: i64,
    /// In the wallet, `2200`.
    pub wallet: i64,
    /// Kept as reserve.
    pub reserve: i64,
    /// Held for a decision.
    pub held: i64,
}

/// Where a movement stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stand {
    /// Before money is taken: `movement` asks whether the code still has room.
    Asking,
    /// It runs, or its result is not known.
    Running,
    /// The money moved.
    Completed,
    /// Final, and no money moved.
    NotPaid,
}

/// A payment to a shop as `movement` has it.
#[derive(Clone, Debug)]
pub struct Sale {
    /// The merchant.
    pub merchant: MerchantId,
    /// The `qrc_`, `lnk_` or `til_` ID that was paid, as the payer named it.
    pub place: Option<String>,
    /// `till_number`, `scan_customer`, `card` or `network_qr`; otherwise the code says it.
    pub method: Option<&'static str>,
    /// The key of a sale that began at the till.
    pub key: Option<String>,
    /// Amount without the tip.
    pub amount: i64,
    /// The tip.
    pub tip: i64,
    /// The fee of the merchant.
    pub fee: i64,
    /// The tax on it.
    pub tax: i64,
    /// The currency.
    pub currency: String,
    /// The reference that customer and merchant see.
    pub reference: Option<String>,
    /// Who paid, only to count returning customers and to ask about relatives.
    pub payer: Option<PartyId>,
    /// Where it stands.
    pub stand: Stand,
    /// When it began.
    pub started_at: Instant,
}

/// What a movement is for this module.
#[derive(Clone, Debug)]
pub enum Moved {
    /// A payment to a shop.
    Sale(Box<Sale>),
    /// Money given back.
    Refund {
        /// The quote that this module asked for, or the ID of the refund for an online shop.
        quote: Option<QuoteId>,
        /// The refund that was named when it was sent.
        refund: Option<String>,
        /// Where it stands.
        stand: Stand,
    },
}

/// A refund that `movement` is asked for. It goes the way of the payment, back to its payer; for a
/// card through `card_acceptance.RefundPayment` with the ID of the refund as key (MER-064, MER-066).
#[derive(Clone, Debug)]
pub struct RefundOrder {
    /// The refund: the same again is the same refund.
    pub refund: String,
    /// The merchant.
    pub merchant: MerchantId,
    /// The payment.
    pub payment: MovementId,
    /// Amount in minor units.
    pub amount: i64,
    /// The currency.
    pub currency: String,
    /// The payment at the processor, for a card.
    pub card_ref: Option<String>,
    /// Why.
    pub reason: String,
    /// The person who approves; nobody for a key of an online shop.
    pub person: Option<PartyId>,
}

/// A sale that begins at the till.
#[derive(Clone, Debug)]
pub struct TillSale {
    /// The same again is the same sale.
    pub key: String,
    /// The merchant.
    pub merchant: MerchantId,
    /// Shop and till.
    pub shop: String,
    /// The till.
    pub till: String,
    /// Amount in minor units, without the tip.
    pub amount: i64,
    /// The tip.
    pub tip: i64,
    /// The currency.
    pub currency: String,
}

/// What the customer or the processor made of a sale.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Started {
    /// It runs; the name at the processor, for a card.
    Runs(Option<String>),
    /// It was refused, and no money moved.
    Refused,
}

/// What became of a charge by the code of a customer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charge {
    /// Not at an end, or not known there yet.
    Open,
    /// There is a movement; it says the rest.
    Moved(MovementId),
    /// Refused, or never begun and too old to begin; no money moved.
    NotPaid,
}

/// What the processor says about a card payment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardNews {
    /// Not at an end, or not known there yet.
    Open,
    /// The card was charged.
    Paid {
        /// The name of the payment at the processor.
        card_ref: String,
        /// Amount in minor units, with the tip.
        amount: i64,
    },
    /// Refused or abandoned; no money moved.
    NotPaid,
}

/// Work elsewhere that follows from a change; the same name again changes nothing there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Errand {
    /// `risk.OpenCase` about a merchant.
    RiskCase {
        /// The merchant.
        merchant: String,
        /// Why, a code.
        reason: String,
    },
    /// An entry in the queue `merchant_review`.
    Review {
        /// The merchant.
        merchant: String,
        /// What is to be looked at, a code.
        reason: String,
    },
    /// `message.Send` to the owner and the managers, or to the number of a till without a phone.
    Tell {
        /// The merchant.
        merchant: String,
        /// What happened, a code.
        kind: String,
        /// The till, for a payment.
        till: Option<String>,
        /// The payment or the notice.
        about: Option<String>,
    },
    /// `party.AddRelation` or `party.EndRelation` with `cashier_of`, as it stands now.
    Relation {
        /// Who.
        party: String,
        /// The shop.
        shop: String,
        /// Whether the person works there.
        held: bool,
    },
    /// Hands evidence or an acceptance to `support` or the processor.
    Dispute {
        /// The dispute there.
        dispute: String,
        /// The merchant accepts the claim.
        accepted: bool,
        /// Documents.
        evidence: Vec<String>,
    },
    /// `wallet.Close` after the end of the merchant.
    CloseWallet {
        /// The wallet.
        wallet: String,
    },
}

/// A paper that the authority registers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paper {
    /// The same for every attempt: the authority counts it once.
    pub id: String,
    /// `receipt` or `credit_note`.
    pub kind: String,
    /// The merchant.
    pub merchant: String,
    /// The shop.
    pub shop: String,
    /// The number of the shop.
    pub number: String,
    /// When it was issued.
    pub issued_at: String,
    /// What was paid or given back.
    pub amount: Money,
    /// The number of the authority for the receipt that a credit note corrects.
    pub corrects: Option<String>,
}

/// What the authority gives a registered paper.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Authority {
    /// Its number.
    pub number: String,
    /// Its signature.
    pub signature: Option<String>,
    /// Its code for the paper.
    pub code: Option<String>,
}

/// One attempt to deliver a notice. The gate signs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// The event, the same on every repeat.
    pub id: String,
    /// The web address.
    pub address: String,
    /// The `webhook`, by which the gate knows the key.
    pub webhook: String,
    /// The JSON.
    pub content: String,
}

/// Settlement batches as `settlement` shows them.
#[derive(Clone, Debug, Default)]
pub struct Batches {
    /// The batches.
    pub batches: Vec<crate::MerchantBatch>,
    /// The lines of the one batch that was asked for.
    pub lines: Vec<crate::MerchantBatchLine>,
    /// The next page.
    pub next: Option<String>,
}

/// Which batches.
#[derive(Clone, Debug, Default)]
pub struct BatchAsk {
    /// One batch with its lines.
    pub batch: Option<SettlementBatchId>,
    /// From this business day.
    pub from: Option<String>,
    /// To this business day.
    pub to: Option<String>,
    /// The page.
    pub page: Option<String>,
}

/// The other modules.
pub trait Outside: Send + Sync {
    /// The settings now.
    fn values(&self) -> impl Future<Output = Answer<Values>> + Send;
    /// `party.CheckRight`: whether the person holds the right for the shop, or for the merchant
    /// (MER-012).
    fn has_right(
        &self,
        person: PartyId,
        place: &str,
        right: &str,
    ) -> impl Future<Output = Answer<bool>> + Send;
    /// Whether the party is known at `level1` or higher (MER-002).
    fn known(&self, party: PartyId) -> impl Future<Output = Answer<bool>> + Send;
    /// The application, if there is one.
    fn application(
        &self,
        application: ApplicationId,
    ) -> impl Future<Output = Answer<Option<Application>>> + Send;
    /// Whether `risk` wants somebody to look at this party before it sells (MER-002).
    fn wants_review(&self, party: PartyId) -> impl Future<Output = Answer<bool>> + Send;
    /// Whether the record belongs to this member of staff or a relative.
    fn own_record(
        &self,
        staff: StaffId,
        party: PartyId,
    ) -> impl Future<Output = Answer<bool>> + Send;
    /// `wallet.Open` of the kind `merchant`; the same again gives the same wallet. The evidence
    /// are the two of the staff who approved the contract, or the application whose terms the
    /// smallest merchants accept.
    fn open_wallet(
        &self,
        owner: PartyId,
        merchant: MerchantId,
        currency: &str,
        evidence: &[String],
    ) -> impl Future<Output = Answer<WalletId>> + Send;
    /// What the merchant has.
    fn funds(
        &self,
        merchant: MerchantId,
        wallet: Option<WalletId>,
    ) -> impl Future<Output = Answer<Funds>> + Send;
    /// `settlement.PayOutNow` of everything unsettled, at the end of a merchant.
    fn pay_out(
        &self,
        reference: &str,
        merchant: MerchantId,
    ) -> impl Future<Output = Answer<()>> + Send;
    /// Ends the payout account at `settlement`, which checks the pass of the owner itself; the
    /// same end again changes nothing. `false`: it is not one of this merchant.
    fn end_payout(
        &self,
        merchant: MerchantId,
        destination: &str,
    ) -> impl Future<Output = Answer<bool>> + Send;
    /// `settlement.ListBatches` and `GetBatch` for this merchant of this party. Nothing: not a
    /// batch of it.
    fn batches(
        &self,
        merchant: MerchantId,
        party: PartyId,
        ask: &BatchAsk,
    ) -> impl Future<Output = Answer<Option<Batches>>> + Send;
    /// What a movement is, as `movement` has it now. Nothing: it is not for a merchant.
    fn moved(&self, movement: MovementId) -> impl Future<Output = Answer<Option<Moved>>> + Send;
    /// Whether the payer and the merchant are declared relatives (MER-083).
    fn related(&self, payer: PartyId, party: PartyId) -> impl Future<Output = Answer<bool>> + Send;
    /// `movement.Quote` of a refund. Nothing: `movement` refuses it.
    fn quote_refund(
        &self,
        order: &RefundOrder,
    ) -> impl Future<Output = Answer<Option<QuoteId>>> + Send;
    /// The refund of an online shop, under the authority of its key (MER-096). Nothing:
    /// `movement` refuses it.
    fn send_refund(
        &self,
        order: &RefundOrder,
    ) -> impl Future<Output = Answer<Option<MovementId>>> + Send;
    /// `movement` with the payer code of a customer as approval; with `ask_payer` the customer
    /// approves on the own phone too (MER-036).
    fn charge_customer(
        &self,
        sale: &TillSale,
        payer_code: &kit_contract::Token,
        ask_payer: bool,
    ) -> impl Future<Output = Answer<Started>> + Send;
    /// What became of a charge by payer code, by its key.
    fn charged(&self, key: &str) -> impl Future<Output = Answer<Charge>> + Send;
    /// `card_acceptance.StartPayment`; the same key gives the same payment.
    fn start_card(&self, sale: &TillSale) -> impl Future<Output = Answer<Started>> + Send;
    /// `card_acceptance.GetPayment` by the key.
    fn card(&self, key: &str) -> impl Future<Output = Answer<CardNews>> + Send;
    /// `movement` books a charged card as `merchant_payment_in`, once for each reference of the
    /// processor.
    fn book_card(
        &self,
        key: &str,
        card_ref: &str,
        amount: i64,
    ) -> impl Future<Output = Answer<MovementId>> + Send;
    /// Work elsewhere.
    fn errand(&self, name: &str, errand: &Errand) -> impl Future<Output = Answer<()>> + Send;
    /// `tax_documents.RegisterDocument`, once for each paper, however often it is asked.
    fn register_paper(&self, paper: &Paper) -> impl Future<Output = Answer<Authority>> + Send;
    /// Sends a notice through the gate; the status of the answer.
    fn deliver(&self, notice: &Notice) -> impl Future<Output = Answer<u16>> + Send;
    /// Whether the text was signed with the private half of this key.
    fn verifies(
        &self,
        public_key: &str,
        text: &str,
        signature: &[u8],
    ) -> impl Future<Output = Answer<bool>> + Send;
    /// The poster of a till, made in the part `worker` from what is `shown` (JSON) and
    /// [`crate::forms::POSTER`]; `content` is its QR code. Nothing: the part of the file is past its
    /// end.
    fn poster(
        &self,
        code: &str,
        shown: &str,
        content: &str,
        position: u32,
    ) -> impl Future<Output = Answer<Option<(FilePart, bool)>>> + Send;
    /// Something that the operators must see. A code, never a value.
    fn alert(&self, what: &'static str) -> impl Future<Output = ()> + Send;
}
