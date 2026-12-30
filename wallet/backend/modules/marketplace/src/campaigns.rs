// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What offers, points and coupons need from `configuration`, `parties`, `consent`, `pricing`,
//! `reporting`, the key service and the host app. An answer that does not come is never a yes.

use kit_contract::{Code, Hash, Token};
use kit_db::Work;
use kit_ids::{Instant, OfferId, PartyId};
use kit_money::Money;

use crate::Unavailable;

/// How a benefit or discount is counted: a fixed value or a share of the amount.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Worth {
    /// A fixed value in minor units of the budget.
    pub fixed: Option<i64>,
    /// A share of the amount in parts per million.
    pub share_ppm: Option<u32>,
    /// The most that one grant gives.
    pub cap: Option<i64>,
}

/// The terms of a coupon (`MKT-090`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CouponTerms {
    /// The common code; without one each person gets a single code.
    pub common_code: Option<Token>,
    /// Uses of a common code in total.
    pub uses: u32,
    /// Uses of one code by one person.
    pub per_person: u32,
    /// From when codes work.
    pub from: Instant,
    /// Until when codes work.
    pub to: Instant,
    /// Whether the partner bears the discount; otherwise the institution does.
    pub borne_by_partner: bool,
}

/// What an offer gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Benefit {
    /// Money back.
    Cashback(Worth),
    /// Points.
    Points(Worth),
    /// The fee that was paid, at most this.
    FreeFee {
        /// The largest fee that is repaid.
        cap: Option<i64>,
    },
    /// A discount on a partner payment.
    Coupon(Worth, CouponTerms),
}

/// The terms of an offer as the approved `configuration` release has them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfferTerms {
    /// Level of the audience.
    pub level: Option<Code>,
    /// Segment of the audience.
    pub segment: Option<Code>,
    /// Tags that a person must all have.
    pub tags: Vec<Code>,
    /// Begin of the period.
    pub from: Instant,
    /// End of the period.
    pub to: Instant,
    /// The budget, in money or points.
    pub budget: Money,
    /// Grants for one person.
    pub person_count: u32,
    /// Value for one person.
    pub person_amount: i64,
    /// The movement type of the condition.
    pub movement_type: Code,
    /// The smallest amount, which also names the currency of the condition.
    pub min_amount: Money,
    /// The largest amount.
    pub max_amount: Option<i64>,
    /// What is given.
    pub benefit: Benefit,
    /// Whether a part may be granted when the whole does not fit (`MKT-072`).
    pub part_allowed: bool,
    /// `market.benefitHold` of this offer, in days.
    pub hold_days: Option<u32>,
}

/// What an audience is made of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Audience {
    /// Level.
    pub level: Option<String>,
    /// Segment.
    pub segment: Option<String>,
    /// Tags.
    pub tags: Vec<String>,
}

/// What `parties` knows of a person for an audience.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    /// Level of the customer.
    pub level: Option<String>,
    /// Segments of the person.
    pub segments: Vec<String>,
    /// Tags of the person.
    pub tags: Vec<String>,
}

/// The rate at which points become money: `money` for every `points`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointRate {
    /// The money.
    pub money: Money,
    /// For this many points.
    pub points: i64,
}

/// What campaigns ask of others.
pub trait Campaigns: Send + Sync {
    /// The terms of an approved release; nothing for any other document.
    fn terms<'a>(&'a self, terms: &'a Code) -> Work<'a, Option<OfferTerms>, Unavailable>;
    /// The audience data of a person; nothing if unknown.
    fn audience_of(&self, person: PartyId) -> Work<'_, Option<Profile>, Unavailable>;
    /// The next persons of an audience after this one.
    fn audience_page<'a>(
        &'a self,
        audience: &'a Audience,
        after: Option<PartyId>,
    ) -> Work<'a, Vec<PartyId>, Unavailable>;
    /// `consent.Check` of `marketing`, now (`MKT-076`).
    fn may_market(&self, person: PartyId) -> Work<'_, bool, Unavailable>;
    /// Sends the marketing about an offer.
    fn market(&self, person: PartyId, offer: OfferId) -> Work<'_, (), Unavailable>;
    /// Tells the customer where the offer was shown that nothing was granted (`MKT-072`).
    fn not_granted(&self, person: PartyId, offer: OfferId) -> Work<'_, (), Unavailable>;
    /// Hands a single code to its person.
    fn hand_code<'a>(
        &'a self,
        person: PartyId,
        offer: OfferId,
        code: &'a Token,
    ) -> Work<'a, (), Unavailable>;
    /// The keyed hash of the key service (`MKT-091`).
    fn keyed_hash<'a>(&'a self, text: &'a str) -> Work<'a, Hash, Unavailable>;
    /// The rate of `pricing` at which points are redeemed; nothing if there is none.
    fn point_rate(&self) -> Work<'_, Option<PointRate>, Unavailable>;
    /// The value of open and pending points of a day, for `reporting` (`MKT-085`).
    fn report_points(&self, at: Instant, open: Money, pending: Money) -> Work<'_, (), Unavailable>;
}
