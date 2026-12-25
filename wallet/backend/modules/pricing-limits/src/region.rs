// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The space of all cases, cut into parts in which every rule either applies or does not.

use std::collections::{BTreeMap, BTreeSet};

use kit_money::Currency;

use crate::Code;
use crate::condition::{Condition, Over};
use crate::facts::{CodeField, Facts, NumberField};
use crate::finding::Finding;

/// The most parts that a check looks at. A set of rules that needs more is refused.
const MAX_PARTS: usize = 200_000;

/// The values that a fact can still have.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Values {
    In(BTreeSet<Code>),
    NotIn(BTreeSet<Code>),
}

/// A set of cases: for each fact its possible values, for each number its range.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Region {
    codes: BTreeMap<CodeField, Values>,
    numbers: BTreeMap<NumberField, (i64, i64)>,
}

impl Region {
    /// The same region with only these values of a fact.
    pub(crate) fn only(mut self, field: CodeField, values: BTreeSet<Code>) -> Self {
        self.codes.insert(field, Values::In(values));
        self
    }

    /// The same region with only this range of a number, both ends included.
    pub(crate) fn within(mut self, field: NumberField, range: (i64, i64)) -> Self {
        self.numbers.insert(field, range);
        self
    }

    pub(crate) fn range(&self, field: NumberField) -> (i64, i64) {
        self.numbers.get(&field).copied().unwrap_or((0, i64::MAX))
    }

    pub(crate) fn middle(&self, field: NumberField) -> i64 {
        let (low, high) = self.range(field);
        low.midpoint(high)
    }

    /// One case of the region. A fact with any value is left out.
    pub(crate) fn sample(&self) -> Facts {
        self.codes
            .iter()
            .fold(Facts::default(), |facts, (field, values)| match values {
                Values::In(values) => match values.first() {
                    Some(value) => facts.with(*field, value.clone()),
                    None => facts,
                },
                Values::NotIn(_) => facts,
            })
    }

    pub(crate) fn is_in(&self, field: CodeField, values: &BTreeSet<Code>) -> Option<bool> {
        match self.codes.get(&field) {
            Some(Values::In(own)) if own.is_subset(values) => Some(true),
            Some(Values::In(own)) if own.is_disjoint(values) => Some(false),
            Some(Values::NotIn(gone)) if values.is_subset(gone) => Some(false),
            None if values.is_empty() => Some(false),
            _ => None,
        }
    }

    pub(crate) fn is_between(
        &self,
        field: NumberField,
        from: Option<i64>,
        to: Option<i64>,
    ) -> Option<bool> {
        let (low, high) = self.range(field);
        let (from, to) = (from.unwrap_or(i64::MIN), to.unwrap_or(i64::MAX));
        if from <= low && high <= to {
            Some(true)
        } else if to < low || high < from || from > to {
            Some(false)
        } else {
            None
        }
    }

    /// Cuts the region along a test, so that the test is decided in each part.
    fn divide(self, test: &Condition, parts: &mut Vec<Self>) {
        match test {
            Condition::Is(field, values) => {
                let (inside, outside) = match self.codes.get(field) {
                    Some(Values::In(own)) => (
                        own.intersection(values).cloned().collect(),
                        Values::In(own.difference(values).cloned().collect()),
                    ),
                    Some(Values::NotIn(gone)) => (
                        values.difference(gone).cloned().collect(),
                        Values::NotIn(gone.union(values).cloned().collect()),
                    ),
                    None => (values.clone(), Values::NotIn(values.clone())),
                };
                let mut rest = self.clone();
                rest.codes.insert(*field, outside);
                parts.push(rest);
                parts.push(self.only(*field, inside));
            }
            Condition::Between(field, from, to) => {
                let (low, high) = self.range(*field);
                let below = from
                    .and_then(|from| from.checked_sub(1))
                    .filter(|end| *end >= low);
                let above = to
                    .and_then(|to| to.checked_add(1))
                    .filter(|start| *start <= high);
                if let Some(end) = below {
                    parts.push(self.clone().within(*field, (low, end)));
                }
                if let Some(start) = above {
                    parts.push(self.clone().within(*field, (start, high)));
                }
                let inside = (from.unwrap_or(low).max(low), to.unwrap_or(high).min(high));
                parts.push(self.within(*field, inside));
            }
            // Only the two tests above ever divide a region.
            Condition::All(_) | Condition::Any(_) | Condition::Not(_) => {}
        }
    }
}

/// A condition as it is seen from a region. With `instead` it is asked as if the movement had
/// this type; so the rules of two types are compared for the same other facts.
#[derive(Clone, Copy)]
pub(crate) struct Asked<'a> {
    pub(crate) when: &'a Condition,
    pub(crate) instead: Option<&'a Code>,
}

/// A part of the space, and for each condition whether it holds there.
pub(crate) struct Part {
    pub(crate) region: Region,
    pub(crate) holds: Vec<bool>,
}

/// Cuts the regions until every condition is decided in every part.
pub(crate) fn cut(start: Vec<Region>, asked: &[Asked<'_>]) -> Result<Vec<Part>, Finding> {
    let mut open = start;
    let mut parts = Vec::new();
    while let Some(region) = open.pop() {
        let mut holds = Vec::with_capacity(asked.len());
        let mut divided = None;
        for Asked { when, instead } in asked {
            let answer = match instead {
                Some(other) => {
                    let types = BTreeSet::from([(*other).clone()]);
                    when.over(&region.clone().only(CodeField::MovementType, types))
                }
                None => when.over(&region),
            };
            match answer {
                Over::Decided(answer) => holds.push(answer),
                Over::Divided(test) => {
                    divided = Some(test);
                    break;
                }
            }
        }
        match divided {
            Some(test) => region.divide(test, &mut open),
            None => parts.push(Part { region, holds }),
        }
        if parts.len().saturating_add(open.len()) > MAX_PARTS {
            return Err(Finding::TooManyCases);
        }
    }
    Ok(parts)
}

/// What a product allows: every combination of these values has to have a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allowed {
    /// The type of the movement.
    pub movement_type: Code,
    /// The currency of the amount.
    pub currency: Currency,
    /// The currency that the receiver gets, if it is another one.
    pub received_currency: Option<Currency>,
    /// The channels.
    pub channels: BTreeSet<Code>,
    /// The roles.
    pub roles: BTreeSet<Code>,
    /// The levels of customers.
    pub levels: BTreeSet<Code>,
    /// The smallest and the largest amount in smallest units.
    pub amounts: (i64, i64),
}

impl Allowed {
    pub(crate) fn region(&self) -> Region {
        Region::default()
            .only(
                CodeField::MovementType,
                BTreeSet::from([self.movement_type.clone()]),
            )
            .only(CodeField::Channel, self.channels.clone())
            .only(CodeField::Role, self.roles.clone())
            .only(CodeField::Level, self.levels.clone())
            .within(NumberField::Amount, self.amounts)
    }

    /// Whether these facts are among the combinations.
    pub(crate) fn covers(&self, facts: &Facts) -> bool {
        let is_in = |field, values: &BTreeSet<Code>| {
            facts
                .code(field)
                .is_some_and(|value| values.contains(value))
        };
        let (from, to) = self.amounts;
        facts.code(CodeField::MovementType) == Some(&self.movement_type)
            && is_in(CodeField::Channel, &self.channels)
            && is_in(CodeField::Role, &self.roles)
            && is_in(CodeField::Level, &self.levels)
            && facts
                .number(NumberField::Amount)
                .is_some_and(|amount| from <= amount && amount <= to)
    }
}
