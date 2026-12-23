// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Prices, taxes, commission, exchange and limits.
//!
//! The pure part calculates from rules and facts and knows neither a database nor a clock. The
//! stored part keeps counters, reservations, rates, commission and own limits; its guarantees
//! stand in the database.

mod calculate;
mod choose;
mod code;
mod commission;
mod condition;
mod curve;
mod error;
mod exchange;
mod facts;
mod fee_list;
mod fees;
mod finding;
mod limit;
mod period;
mod place;
mod region;
mod tariff;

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
pub use error::{LimitRefusal, PricingError, PricingRefusal, Reached};
pub use exchange::{CheckedMargins, ExchangeQuote, MarginRule, MarginSet, MidRate, exchange};
pub use facts::{CodeField, Facts, NEVER, NumberField};
pub use fee_list::{FeeList, FeeListEntry, FeeListTax, fee_list};
pub use fees::{
    Charge, ChargePayer, CheckedFees, FeeRule, FeeSchedule, FreeAllowance, GiveBack, Payer,
};
pub use finding::{Example, Finding};
pub use limit::{
    Effect, Group, Limit, LimitHours, LimitSet, Measure, Owner, Scope, Side, check_limits,
};
pub use period::{Calendar, DayWindow, LocalZone, Period};
pub use place::{
    FeeMaximum, Packs, PlaceMark, PlaceRules, Places, Tax, TaxBase, TaxPayer, TaxValue,
};
pub use region::Allowed;
pub use tariff::{Band, BandValue, Tariff, TariffKind};
