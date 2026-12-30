// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A movement as limits see it, and the values that one customer has of their own.

use std::collections::{BTreeMap, BTreeSet};

use kit_ids::Instant;
use kit_money::{Money, PositiveMoney};

use crate::Code;
use crate::calculate::FreeMovements;
use crate::facts::Facts;
use crate::limit::Effect;
use crate::limit::Scope;
use crate::period::{DayWindow, Period};
use crate::place::Places;

/// One side of a movement as limits see it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LimitSide {
    /// The facts about the party, its device and the channel. A fact that is left out counts as
    /// if every limit that asks for it applied.
    pub facts: Facts,
    /// The places of this side.
    pub places: Places,
    /// The names of the counters: party, wallet, device and so on.
    pub keys: BTreeMap<Scope, Code>,
}

/// A movement for which limits are checked.
#[derive(Debug, Clone)]
pub struct LimitRequest {
    /// The type of the movement.
    pub movement_type: Code,
    /// The moment at which it counts.
    pub at: Instant,
    /// The amount that is sent.
    pub sent: PositiveMoney,
    /// The amount that is received.
    pub received: PositiveMoney,
    /// The side from which money goes, if it is a customer of the institution.
    pub source: Option<LimitSide>,
    /// The side to which money comes, if it is a customer of the institution.
    pub receiver: Option<LimitSide>,
    /// Whether the person who approves is the receiver, for example of a top-up. Only then does
    /// a refusal say more than that the receiver cannot receive this amount.
    pub receiver_approves: bool,
    /// The name of the receiver for limits on pairs and on the number of receivers.
    pub counterparty: Option<Code>,
    /// The effects above a maximum that are already fulfilled: a stronger approval was given, or
    /// staff have decided.
    pub fulfilled: BTreeSet<Effect>,
    /// The free movement that the price has promised.
    pub free: Option<FreeMovements>,
}

/// A value that a customer or staff have set for one customer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Personal {
    /// Own limits by group and period.
    pub own: Vec<OwnValue>,
    /// Hours that the customer has chosen, by limit.
    pub hours: Vec<(Code, DayWindow)>,
    /// Higher limits that staff have granted, by limit.
    pub temporary: Vec<(Code, i64)>,
}

/// An own limit of a customer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnValue {
    /// The group of movements.
    pub group: Code,
    /// `Movement` or `Day`.
    pub period: Period,
    /// The largest amount, or nothing for no own limit.
    pub maximum: Option<Money>,
    /// A higher value that has not started: the value and its start.
    pub waiting: Option<(Option<Money>, Instant)>,
}
