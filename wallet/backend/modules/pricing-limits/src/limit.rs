// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Limits as data: what is counted, for whom, over which period, and when.

use std::collections::BTreeSet;

use kit_money::Currency;

use crate::Code;
use crate::condition::Condition;
use crate::period::{DayWindow, Period};

/// What a limit counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Measure {
    /// The sum of the amounts.
    Amount,
    /// The number of movements.
    Count,
    /// The balance of the wallet after money has come in.
    Balance,
    /// The number of different receivers.
    Receivers,
}

impl Measure {
    /// The name in documents and in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Amount => "amount",
            Self::Count => "count",
            Self::Balance => "balance",
            Self::Receivers => "receivers",
        }
    }

    pub(crate) const fn is_money(self) -> bool {
        matches!(self, Self::Amount | Self::Balance)
    }
}

/// Whose counter a limit uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Scope {
    /// The person or organisation.
    Party,
    /// The wallet.
    Wallet,
    /// The device.
    Device,
    /// The outlet.
    Outlet,
    /// The agent with all outlets.
    Agent,
    /// The merchant.
    Merchant,
    /// The channel.
    Channel,
    /// Sender and receiver together.
    Pair,
    /// The whole institution.
    Institution,
}

impl Scope {
    /// The name in documents and events.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Party => "party",
            Self::Wallet => "wallet",
            Self::Device => "device",
            Self::Outlet => "outlet",
            Self::Agent => "agent",
            Self::Merchant => "merchant",
            Self::Channel => "channel",
            Self::Pair => "pair",
            Self::Institution => "institution",
        }
    }
}

/// The side of a movement to which a limit belongs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// The side from which money goes.
    Source,
    /// The side to which money comes.
    Receiver,
}

/// What happens above the maximum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Effect {
    /// The movement is refused.
    Refuse,
    /// The movement needs a stronger approval.
    ApproveMore,
    /// The movement is held for a decision of staff.
    Hold,
}

/// Who has set a limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Owner {
    /// The country pack.
    Country,
    /// The institution.
    Institution,
    /// A product.
    Product,
    /// The customer.
    Customer,
    /// Staff, for one customer and a set time.
    Staff,
}

/// The movements that count together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// The name of the group.
    pub code: Code,
    /// Its movement types; nothing stands for every type.
    pub movement_types: Option<BTreeSet<Code>>,
}

impl Group {
    /// Whether this type of movement counts.
    #[must_use]
    pub fn counts(&self, movement_type: &Code) -> bool {
        self.movement_types
            .as_ref()
            .is_none_or(|types| types.contains(movement_type))
    }

    pub(crate) fn lies_in(&self, other: &Self) -> bool {
        match (&self.movement_types, &other.movement_types) {
            (_, None) => true,
            (None, Some(_)) => false,
            (Some(own), Some(other)) => own.is_subset(other),
        }
    }
}

/// Hours of the day in which a limit holds, at the place of the customer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitHours {
    /// The hours if the customer has chosen none.
    pub hours: DayWindow,
    /// The other hours that the customer may choose. All end at the same time.
    pub choices: Vec<DayWindow>,
}

/// One limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limit {
    /// The name, for example `p2p_day_level1`. The counter belongs to it, not to a version.
    pub code: Code,
    /// What is counted.
    pub measure: Measure,
    /// Whose counter is used.
    pub scope: Scope,
    /// The side of the movement to which the limit belongs.
    pub side: Side,
    /// Over which period.
    pub period: Period,
    /// Which movements count.
    pub group: Group,
    /// When it applies. An unknown fact counts as fulfilled, so that the limit is not avoided.
    pub when: Condition,
    /// The smallest amount of one payment.
    pub minimum: Option<i64>,
    /// The largest value; nothing means that it is only counted.
    pub maximum: Option<i64>,
    /// The currency of an amount or a balance; nothing for a number.
    pub currency: Option<Currency>,
    /// What happens above the maximum.
    pub effect: Effect,
    /// Who has set it.
    pub owner: Owner,
    /// Whether a returned movement frees the counter while its period runs.
    pub frees_on_return: bool,
    /// The hours of the day, if it does not hold all day.
    pub hours: Option<LimitHours>,
}

impl Limit {
    /// Whether the fields fit each other.
    pub(crate) fn is_possible(&self) -> bool {
        let is_payment = self.period == Period::Movement;
        let measure_fits = match self.measure {
            Measure::Amount => true,
            Measure::Balance => {
                self.period == Period::Always
                    && self.scope == Scope::Wallet
                    && self.side == Side::Receiver
            }
            // A number without an end of its period could not name a time at which more is possible.
            Measure::Count | Measure::Receivers => !is_payment && self.period != Period::Always,
        };
        let hours_fit = self.hours.as_ref().is_none_or(|hours| {
            matches!(self.period, Period::Day | Period::Movement)
                && hours
                    .choices
                    .iter()
                    .all(|choice| choice.has_same_end(hours.hours))
        });
        // The sign belongs to the names that the module makes for own limits and free movements.
        !self.code.as_str().contains(':')
            && measure_fits
            && hours_fit
            && self.measure.is_money() == self.currency.is_some()
            && self
                .maximum
                .is_none_or(|maximum| maximum >= self.minimum.unwrap_or(0))
            && self
                .minimum
                .is_none_or(|minimum| minimum >= 0 && is_payment && self.measure == Measure::Amount)
    }
}

/// The version of the limits of an institution and its products, as it comes from the
/// configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitSet {
    /// The name of the set.
    pub code: Code,
    /// Its version.
    pub version: u32,
    /// Its start.
    pub effective_from: kit_ids::Instant,
    /// The limits.
    pub limits: Vec<Limit>,
    /// The groups for which a customer may set own limits.
    pub own_groups: Vec<Group>,
    /// The currency of own limits.
    pub own_currency: Currency,
}
