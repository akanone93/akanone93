// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A call without a person (`ARC-088`): the receiving part returns only the fields registered
//! for the purpose, counts them, and refuses above the rate of the purpose.

use std::num::NonZeroU32;
use std::time::Duration;

use kit_contract::{Caller, Module, Object, Principal};
use kit_errors::GeneralError;
use kit_ids::Instant;

use crate::count::{Counter, Window};

/// What one module may read for one of its purposes.
#[derive(Clone, Copy, Debug)]
pub struct Rule {
    /// The module that calls.
    pub caller: Module,
    /// Its purpose: one of its own operations.
    pub purpose: &'static str,
    /// The fields that are returned.
    pub fields: &'static [&'static str],
    /// The most records in a minute.
    pub per_minute: u32,
}

/// Why a call without a person is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PurposeRefusal {
    /// Not a module without a person, or no rule for its purpose.
    Unknown,
    /// A field that the rule does not register.
    Field,
    /// Above the rate.
    Rate(Duration),
}

impl From<PurposeRefusal> for GeneralError {
    /// `WLT-0005`, or `WLT-0009` above the rate.
    fn from(refusal: PurposeRefusal) -> Self {
        match refusal {
            PurposeRefusal::Unknown | PurposeRefusal::Field => Self::NotAllowed,
            PurposeRefusal::Rate(after) => Self::TooManyRequests { after },
        }
    }
}

/// The registered purposes of one receiving part.
pub struct Purposes {
    rules: Vec<Rule>,
    instances: NonZeroU32,
    counted: Counter<(Module, &'static str)>,
}

impl Purposes {
    /// Nothing for a rule whose purpose its module does not have, without fields or rate, or
    /// that stands twice.
    #[must_use]
    pub fn new(rules: Vec<Rule>, instances: NonZeroU32) -> Option<Self> {
        let sound = rules.iter().enumerate().all(|(place, rule)| {
            let twice = rules
                .iter()
                .skip(place.saturating_add(1))
                .any(|other| (other.caller, other.purpose) == (rule.caller, rule.purpose));
            !twice
                && !rule.fields.is_empty()
                && rule.per_minute > 0
                && rule.caller.purposes().contains(&rule.purpose)
        });
        let keys = rules.len().max(1);
        sound.then(|| Self {
            rules,
            instances,
            counted: Counter::new(keys),
        })
    }

    /// Admits a call that asks for `fields` of `records` records. One field too many refuses the
    /// whole call. Each instance counts its share of the rate.
    ///
    /// # Errors
    /// See [`PurposeRefusal`].
    pub fn ask(
        &self,
        principal: &Principal,
        fields: &[&str],
        records: u32,
        now: Instant,
    ) -> Result<Granted, PurposeRefusal> {
        let without_person = principal.caller() == Caller::System && principal.party().is_none();
        let asked = principal.calling_module().zip(principal.purpose());
        let rule = asked
            .filter(|_| without_person)
            .and_then(|(module, purpose)| {
                let own = |r: &&Rule| r.caller == module && r.purpose == purpose;
                self.rules.iter().find(own)
            })
            .ok_or(PurposeRefusal::Unknown)?;
        if fields.is_empty() || fields.iter().any(|field| !rule.fields.contains(field)) {
            return Err(PurposeRefusal::Field);
        }
        let window = Window {
            limit: rule
                .per_minute
                .checked_div(self.instances.get())
                .unwrap_or(0)
                .max(1),
            span: Duration::from_secs(60),
        };
        let key = (rule.caller, rule.purpose);
        self.counted
            .take(&key, window, records.max(1), now)
            .map_err(PurposeRefusal::Rate)?;
        Ok(Granted(fields.iter().map(|f| (*f).to_owned()).collect()))
    }
}

/// The fields that an admitted call gets.
#[derive(Debug, PartialEq, Eq)]
pub struct Granted(Vec<String>);

impl Granted {
    /// Removes every member that the call may not get.
    pub fn keep(&self, record: &mut Object) {
        record.retain(|name, _| self.0.contains(name));
    }
}
