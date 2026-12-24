// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module is given: its settings and the few things it asks of others.

use core::future::Future;
use core::pin::Pin;
use std::sync::Arc;

use crate::RiskConfirmation;
use crate::rules::RuleSet;

/// A call to another part that takes time.
pub type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The settings of `risk.md` §9 and the rules in force, as the configuration hands them in.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The rules in force.
    pub rules: RuleSet,
    /// The currency of the institution.
    pub currency: String,
    /// The country of the institution.
    pub home_country: String,
    /// Seconds between the time zone of the institution and UTC.
    pub zone_offset_seconds: i32,
    /// `risk.decisionDeadline`, in milliseconds.
    pub decision_deadline_ms: u64,
    /// `risk.scoreTimeout`, in milliseconds.
    pub score_timeout_ms: u64,
    /// `risk.signalMaxLag`, in seconds.
    pub signal_max_lag_seconds: u64,
    /// `risk.distinctMax`.
    pub distinct_max: i32,
    /// `risk.blockConfirmTime`, in seconds.
    pub block_confirm_seconds: u32,
    /// `risk.listEntryLife` for block, allow and watch entries, in seconds.
    pub list_life_seconds: [u64; 3],
    /// `risk.simStatusMaxAge`, in seconds.
    pub sim_max_age_seconds: u64,
    /// `trust.hintMaxAge`, in seconds.
    pub hint_max_age_seconds: u64,
    /// `risk.signalSample`.
    pub signal_sample: i32,
    /// `risk.upkeepBatch`: rows that one run of the background work takes.
    pub upkeep_batch: i32,
}

impl Settings {
    /// The defaults of the document with these rules.
    #[must_use]
    pub fn new(rules: RuleSet, currency: &str, home_country: &str) -> Self {
        Self {
            rules,
            currency: currency.to_owned(),
            home_country: home_country.to_owned(),
            zone_offset_seconds: 0,
            decision_deadline_ms: 80,
            score_timeout_ms: 40,
            signal_max_lag_seconds: 60,
            distinct_max: 1_000,
            block_confirm_seconds: 86_400,
            list_life_seconds: [730 * 86_400, 90 * 86_400, 365 * 86_400],
            sim_max_age_seconds: 72 * 3_600,
            hint_max_age_seconds: 60,
            signal_sample: 1_000,
            upkeep_batch: 1_000,
        }
    }
}

/// What the module asks of the parts around it. Whatever is not supplied is refused or unknown.
pub trait Ports: Send + Sync {
    /// The present settings.
    fn settings(&self) -> Arc<Settings>;

    /// Whether the evidence is `approve+` of this person, or two staff signatures, over exactly
    /// this content (`RSK-009`).
    fn protection_evidence<'a>(
        &'a self,
        _party: &'a str,
        _content: &'a str,
        _evidence: &'a [RiskConfirmation],
    ) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }

    /// Whether the pass of the phone, or the USSD session, is the person's own (`RSK-007`).
    fn person_answered<'a>(&'a self, _party: &'a str, _proof: &'a str) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }

    /// The account number behind a payee, for the lists. It is hashed at once and not kept.
    fn account_of<'a>(&'a self, _payee: &'a str) -> Later<'a, Option<String>> {
        Box::pin(core::future::ready(None))
    }

    /// The outside score of an act, where the connector `fraud_monitoring` is active.
    fn score<'a>(&'a self, _subject: &'a str) -> Option<Later<'a, Option<u32>>> {
        None
    }

    /// Staff are to be told that the events are behind (`RSK-015`).
    fn events_behind(&self) {}

    /// Whether the connector `fraud_monitoring` is to be told of decisions (`RSK-051`).
    fn reports_to_connector(&self) -> bool {
        false
    }

    /// Hands one report to the connector: IDs, codes and amounts only. Whether it took it.
    fn report<'a>(&'a self, _body: &'a str) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }

    /// Tells the owner of a list entry that it ends soon (`RSK-040`). Whether it was done.
    fn tell_owner<'a>(&'a self, _owner: &'a str, _entry: &'a str) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }

    /// Staff are to be told that signals differ from their recalculation (`RSK-014`).
    fn signals_differ(&self, _count: i64) {}
}
