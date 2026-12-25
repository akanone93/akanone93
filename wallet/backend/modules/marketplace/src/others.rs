// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `consent`, `parties`, `movement` and the partner's server, as far as the marketplace needs
//! them. An answer that does not come is never a yes.

use kit_contract::{PersonalText, Refused};
use kit_db::Work;
use kit_ids::{
    ApprovalId, Instant, MandateId, MovementId, PartnerId, PartyId, PaymentRequestId, QuoteId,
    ShopId,
};
use kit_money::Money;

use crate::{MarketPeriod, MarketProfile, MarketScope, Unavailable};

/// `consent`, for the purpose `partner_share` with the partner as receiver (`MKT-030`).
pub trait Consents: Send + Sync {
    /// `consent.Give`, once for each key; the reference of the record.
    fn give<'a>(
        &'a self,
        person: PartyId,
        partner: PartnerId,
        scope: MarketScope,
        key: &'a str,
    ) -> Work<'a, String, Unavailable>;
    /// `consent.Check` (`MKT-034`).
    fn consented(
        &self,
        person: PartyId,
        partner: PartnerId,
        scope: MarketScope,
    ) -> Work<'_, bool, Unavailable>;
}

/// `parties`, about persons and the names of organisations.
pub trait People: Send + Sync {
    /// Whether the customer is in good order now.
    fn in_order(&self, person: PartyId) -> Work<'_, bool, Unavailable>;
    /// The data of these scopes; more than asked is dropped.
    fn profile<'a>(
        &'a self,
        person: PartyId,
        scopes: &'a [MarketScope],
    ) -> Work<'a, MarketProfile, Unavailable>;
    /// Whether this registration made the person a customer for the first time; nothing if
    /// unknown.
    fn newcomer(&self, person: PartyId) -> Work<'_, Option<bool>, Unavailable>;
    /// Everything that the two share (`MKT-114`); nothing if it cannot be told.
    fn ties(&self, referrer: PartyId, referee: PartyId) -> Work<'_, Option<Vec<Tie>>, Unavailable>;
    /// Whether this signature over the text holds under the public key; nothing if it cannot
    /// be told.
    fn verifies<'a>(
        &'a self,
        public_key: &'a str,
        text: &'a str,
        signature: &'a [u8],
    ) -> Work<'a, Option<bool>, Unavailable>;
    /// The registered name of an organisation, if it is known.
    fn registered_name(&self, organisation: PartyId)
    -> Work<'_, Option<PersonalText>, Unavailable>;
}

/// What two persons share, which refuses the reward of a referral (`MKT-114`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tie {
    /// A device.
    Device,
    /// An identity document.
    Document,
    /// An account relation.
    Account,
    /// The history of a phone number.
    PhoneHistory,
    /// The referred person was a customer before.
    CustomerBefore,
}

/// What the server of a partner is told. It carries no data of a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// `deletion` or `payment`.
    pub kind: String,
    /// The partner customer number or the request.
    pub subject: String,
    /// What happened.
    pub word: String,
}

/// The signed notices to partner servers.
pub trait Notices: Send + Sync {
    /// Sends it; `true` only when the partner has confirmed it.
    fn notify<'a>(&'a self, partner: PartnerId, notice: &'a Notice) -> Work<'a, bool, Unavailable>;
}

/// What `movement.Quote` is asked for a payment request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuoteAsk {
    /// The request, under which the quote is made once.
    pub request: PaymentRequestId,
    /// Who pays.
    pub payer: PartyId,
    /// The shop that is paid.
    pub shop: ShopId,
    /// What is paid.
    pub amount: Money,
    /// The fee rule of `pricing` that the movement uses (`MKT-063`).
    pub fee_code: String,
}

/// The quote of `movement`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quote {
    /// Its ID, which the customer approves at `movement`.
    pub id: QuoteId,
    /// Its end.
    pub expires_at: Instant,
}

/// A movement of type `refund` from the shop of the partner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefundAsk {
    /// The movement, under which it is made once.
    pub movement: MovementId,
    /// The payment that is given back.
    pub payment: MovementId,
    /// The shop that pays.
    pub shop: ShopId,
    /// Who gets it.
    pub payer: PartyId,
    /// How much.
    pub amount: Money,
}

/// A mandate that the customer has approved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MandateAsk {
    /// The mandate.
    pub mandate: MandateId,
    /// The customer's approval of it.
    pub approval: ApprovalId,
    /// Who pays.
    pub payer: PartyId,
    /// The shop that is paid.
    pub shop: ShopId,
    /// The largest charge.
    pub max_per_charge: Money,
    /// The largest sum in a period.
    pub max_per_period: Money,
    /// The period.
    pub period: MarketPeriod,
    /// The end.
    pub valid_to: Instant,
}

/// A movement under a mandate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChargeAsk {
    /// The movement, under which it is made once.
    pub movement: MovementId,
    /// The mandate.
    pub mandate: MandateId,
    /// The approval to which the movement refers (`MKT-052`).
    pub approval: ApprovalId,
    /// Who pays.
    pub payer: PartyId,
    /// The shop that is paid.
    pub shop: ShopId,
    /// What is taken.
    pub amount: Money,
    /// The fee rule of `pricing` that the movement uses.
    pub fee_code: String,
}

/// The movements that benefits, points and coupons need (`MKT-075`, `MKT-080`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RewardKind {
    /// Money from the institution: `promotion_credit`.
    PromotionCredit,
    /// Points to the person: `points_earn`.
    PointsEarn,
    /// Points from the person: `points_redeem`, with or without a money part.
    PointsRedeem,
}

/// One movement of a benefit, of an expiry or of a redemption.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RewardAsk {
    /// The movement, under which it is made once.
    pub movement: MovementId,
    /// Its type.
    pub kind: RewardKind,
    /// The person.
    pub party: PartyId,
    /// The shop that is credited in place of the person.
    pub shop: Option<ShopId>,
    /// The money part.
    pub money: Option<Money>,
    /// The points part.
    pub points: Option<Money>,
}

/// The decision of the engine about what was sent to it.
pub enum Sent {
    /// Taken; its end is told to the module later.
    Accepted,
    /// Refused with the code of the engine, such as `WLT-1003`; nothing was moved.
    Refused(Box<Refused>),
}

/// `movement`. Every call can be repeated with the same content and has one effect.
pub trait Engine: Send + Sync {
    /// `movement.Quote`.
    fn quote<'a>(&'a self, ask: &'a QuoteAsk) -> Work<'a, Quote, Unavailable>;
    /// A refund.
    fn refund<'a>(&'a self, ask: &'a RefundAsk) -> Work<'a, Sent, Unavailable>;
    /// A charge under a mandate, by role `system` (`MKT-052`).
    fn charge<'a>(&'a self, ask: &'a ChargeAsk) -> Work<'a, Sent, Unavailable>;
    /// A `promotion_credit`, `points_earn` or `points_redeem` (`MKT-075`, `MKT-081`).
    fn reward<'a>(&'a self, ask: &'a RewardAsk) -> Work<'a, Sent, Unavailable>;
    /// The fee that the person paid on this completed movement; nothing if the movement is
    /// not completed, has no fee or is not the person's.
    fn fee_of(&self, movement: MovementId, payer: PartyId) -> Work<'_, Option<Money>, Unavailable>;
    /// `movement.PutMandate`.
    fn put_mandate<'a>(&'a self, mandate: &'a MandateAsk) -> Work<'a, (), Unavailable>;
    /// `movement.EndMandate`; no charge of it is taken afterwards.
    fn end_mandate(&self, mandate: MandateId) -> Work<'_, (), Unavailable>;
}
