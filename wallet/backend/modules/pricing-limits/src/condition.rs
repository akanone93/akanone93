// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Conditions of rules: fixed fields and operators, joined by `all`, `any` and `not`.

use std::collections::BTreeSet;

use crate::Code;
use crate::facts::{CodeField, Facts, NumberField};
use crate::region::Region;

/// When a rule applies. There are no free expressions, so that gaps and overlaps can be found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Condition {
    /// Every part holds; without parts it always holds.
    All(Vec<Condition>),
    /// At least one part holds; without parts it never holds.
    Any(Vec<Condition>),
    /// The part does not hold.
    Not(Box<Condition>),
    /// The fact is one of these values.
    Is(CodeField, BTreeSet<Code>),
    /// The number lies between both ends, which belong to it. An end can be open.
    Between(NumberField, Option<i64>, Option<i64>),
}

/// Whether a condition holds. What is not known stays unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Truth {
    /// It holds.
    Yes,
    /// It does not hold.
    No,
    /// A fact is missing that decides it.
    Unknown,
}

/// The answer for a whole region: decided, or the first test that divides it.
pub(crate) enum Over<'a> {
    Decided(bool),
    Divided(&'a Condition),
}

impl Condition {
    /// The condition that always holds.
    #[must_use]
    pub const fn always() -> Self {
        Self::All(Vec::new())
    }

    /// The fact is one of these values.
    pub fn is(field: CodeField, values: impl IntoIterator<Item = Code>) -> Self {
        Self::Is(field, values.into_iter().collect())
    }

    /// Whether the condition holds for these facts.
    #[must_use]
    pub fn holds(&self, facts: &Facts) -> Truth {
        let known = |answer: Option<bool>| match answer {
            Some(true) => Truth::Yes,
            Some(false) => Truth::No,
            None => Truth::Unknown,
        };
        match self {
            Self::All(parts) => parts.iter().fold(Truth::Yes, |so_far, part| {
                match (
                    so_far,
                    so_far == Truth::No || part.holds(facts) == Truth::No,
                ) {
                    (_, true) => Truth::No,
                    (Truth::Yes, false) => part.holds(facts),
                    (other, false) => other,
                }
            }),
            Self::Any(parts) => parts.iter().fold(Truth::No, |so_far, part| {
                match (
                    so_far,
                    so_far == Truth::Yes || part.holds(facts) == Truth::Yes,
                ) {
                    (_, true) => Truth::Yes,
                    (Truth::No, false) => part.holds(facts),
                    (other, false) => other,
                }
            }),
            Self::Not(part) => match part.holds(facts) {
                Truth::Yes => Truth::No,
                Truth::No => Truth::Yes,
                Truth::Unknown => Truth::Unknown,
            },
            Self::Is(field, values) => {
                known(facts.code(*field).map(|value| values.contains(value)))
            }
            Self::Between(field, from, to) => known(facts.number(*field).map(|number| {
                from.is_none_or(|from| number >= from) && to.is_none_or(|to| number <= to)
            })),
        }
    }

    /// Whether the condition holds everywhere or nowhere in the region.
    pub(crate) fn over<'a>(&'a self, region: &Region) -> Over<'a> {
        let joined = |parts: &'a [Self], ends_with: bool| {
            let mut divided = None;
            for part in parts {
                match part.over(region) {
                    Over::Decided(answer) if answer == ends_with => return Over::Decided(answer),
                    Over::Decided(_) => {}
                    Over::Divided(test) => divided = divided.or(Some(test)),
                }
            }
            divided.map_or(Over::Decided(!ends_with), Over::Divided)
        };
        let test = |answer: Option<bool>| answer.map_or(Over::Divided(self), Over::Decided);
        match self {
            Self::All(parts) => joined(parts, false),
            Self::Any(parts) => joined(parts, true),
            Self::Not(part) => match part.over(region) {
                Over::Decided(answer) => Over::Decided(!answer),
                divided @ Over::Divided(_) => divided,
            },
            Self::Is(field, values) => test(region.is_in(*field, values)),
            Self::Between(field, from, to) => test(region.is_between(*field, *from, *to)),
        }
    }
}
