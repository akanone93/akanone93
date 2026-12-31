// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Prices, taxes, commission, exchange and limits.
//!
//! The pure part calculates from rules and facts and knows neither a database nor a clock. The
//! stored part keeps counters, reservations, rates, commission and own limits; its guarantees
//! stand in the database.

mod book;
mod calculate;
mod choose;
mod claim;
mod code;
mod commission;
mod condition;
mod counted;
mod country;
mod curve;
mod document;
mod error;
mod exchange;
mod facts;
mod fee_list;
mod fees;
mod finding;
mod interface;
mod judge;
mod limit;
mod limit_rules;
mod module;
mod once;
mod owner;
mod period;
mod place;
mod queries;
mod refusals;
mod region;
mod request;
mod rise;
mod serve;
mod shown;
mod store;
mod tariff;
mod tell;
mod trial;

pub use book::CounterBook;
pub use calculate::{
    FreeMovements, LineKind, Price, PriceLine, PriceRequest, Refund, WaivedCharge, give_back, price,
};
pub use code::Code;
pub use commission::{
    CheckedCommission, Commission, CommissionBase, CommissionLine, CommissionPlan,
    CommissionRequest, CommissionRule, CommissionShares, PairSoFar, Receiver, Withheld,
    Withholding, take_back,
};
pub use condition::{Condition, Truth};
pub use counted::{Counted, KINDS, Kind};
pub use country::{CountryValues, Stated, Unread, place_rules};
pub use document::{Unreadable, commission, fees, limits, rates};
pub use error::{LimitRefusal, PricingFault, PricingRefusal, Reached};
pub use exchange::{CheckedMargins, ExchangeQuote, MarginRule, MarginSet, MidRate, exchange};
pub use facts::{CodeField, Facts, NEVER, NumberField};
pub use fee_list::{FeeList, FeeListEntry, FeeListTax, fee_list};
pub use fees::{
    Charge, ChargePayer, CheckedFees, FeeRule, FeeSchedule, FreeAllowance, GiveBack, Payer,
};
pub use finding::{Example, Finding};
pub use interface::*;
pub use judge::{Demand, Verdict};
pub use limit::{Effect, Group, Limit, LimitHours, LimitSet, Measure, Owner, Scope, Side};
pub use limit_rules::{LimitRules, ReferenceRates};
pub use module::{Cell, Customer, Learned, Outbox, PricingModule, Work};
pub use owner::{
    Checked, Documents, History, PRICE_KINDS, PastMovement, PriceDraft, PriceNotice, PriceOwner,
    Surroundings, Unknown,
};
pub use period::{Calendar, DayWindow, LocalZone, Period};
pub use place::{
    FeeMaximum, Packs, PlaceMark, PlaceRules, Places, Tax, TaxBase, TaxPayer, TaxValue,
};
pub use queries::QUERIES;
pub use refusals::PricingError;
pub use region::Allowed;
pub use request::{LimitRequest, LimitSide, OwnValue, Personal};
pub use store::{
    CommissionBooking, LimitReached, LockedLimits, MIGRATIONS, NewRate, OwnChange, OwnLimitChange,
    Payable, PricingLimits, Remaining, Reserved, StoredRate, Taken, TemporaryGrant, TwoPeople,
    UsableRate,
};
pub use tariff::{Band, BandValue, Tariff, TariffKind};
pub use tell::{EventOutbox, Storage};
pub use trial::{Priced, TRIAL_DAYS, Trial, TrialData, trial};

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

/// The checks that every implementation of [`PricingApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, OPERATIONS, PricingError};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, PricingError>(bench, OPERATIONS, CASES, &[]).await
    }
}
