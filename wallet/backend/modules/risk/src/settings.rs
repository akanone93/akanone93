// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module is given: its settings and the few things it asks of others.

use core::future::Future;
use core::pin::Pin;
use std::sync::Arc;

use crate::RiskConfirmation;
use crate::release::RuleVersion;
use crate::rules::Catalog;
use crate::screen::{Person, ScreenAnswer};

/// A call to another part that takes time.
pub type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The settings of `risk.md` §9 and the rules in force, as the configuration hands them in.
#[derive(Debug, Clone)]
pub struct Settings {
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
    /// `risk.silentPeriod`, in seconds.
    pub silent_period_seconds: u32,
    /// `risk.urgentRuleLife`, in seconds.
    pub urgent_life_seconds: u32,
    /// `risk.surgeFactor`, in tenths.
    pub surge_factor_tenths: u16,
    /// `risk.screeningDeadline`, in milliseconds.
    pub screening_deadline_ms: u64,
    /// Whether `risk.screeningHoldFrom` is `weak`; `close` otherwise.
    pub hold_weak: bool,
    /// `risk.nameSimilarity`, in percent.
    pub name_similarity_percent: u8,
    /// `risk.screeningListMaxAge`, in seconds.
    pub list_max_age_seconds: u32,
    /// `risk.clearanceLife`, in seconds.
    pub clearance_life_seconds: u32,
}

impl Settings {
    /// The defaults of the document.
    #[must_use]
    pub fn new(currency: &str, home_country: &str) -> Self {
        Self {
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
            silent_period_seconds: 7 * 86_400,
            urgent_life_seconds: 72 * 3_600,
            surge_factor_tenths: 30,
            screening_deadline_ms: 3_000,
            hold_weak: false,
            name_similarity_percent: 85,
            list_max_age_seconds: 48 * 3_600,
            clearance_life_seconds: 365 * 86_400,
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

    /// What a set of rules may name.
    fn catalog(&self) -> Catalog {
        Catalog::default()
    }

    /// Whether this is the signature of this person of the staff over this digest. It is
    /// checked against keys that the instance trusts itself (`RSK-032`).
    fn signed(&self, _staff: &str, _digest: &[u8], _signature: &[u8]) -> bool {
        false
    }

    /// The content of a version of the kind `risk_rules` that `configuration` holds.
    fn rule_version<'a>(&'a self, _version: &'a str) -> Later<'a, Option<RuleVersion>> {
        Box::pin(core::future::ready(None))
    }

    /// `config.PutTrial`: whether the result was taken. `run` is `trial` or `silent`.
    fn put_trial<'a>(
        &'a self,
        _content_hash: &'a [u8],
        _run: &'a str,
        _result: &'a str,
    ) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }

    /// The facts of the reference data, one JSON object for each act (`RSK-030`).
    fn reference_acts(&self) -> Vec<String> {
        Vec::new()
    }

    /// Staff are to be told that far more acts are stopped than usual (`RSK-035`).
    fn surge(&self, _rules: &[String]) {}

    /// Asks the connector `screening` about one subject; nothing without an answer.
    fn screen<'a>(
        &'a self,
        _subject: &'a str,
        _screening: &'a str,
    ) -> Later<'a, Option<ScreenAnswer>> {
        Box::pin(core::future::ready(None))
    }

    /// The names and the year of birth of a subject, to be compared and not kept.
    fn person<'a>(&'a self, _subject: &'a str) -> Later<'a, Option<Person>> {
        Box::pin(core::future::ready(None))
    }

    /// The names of an entry of a list.
    fn entry_names<'a>(&'a self, _list: &'a str, _entry: &'a str) -> Later<'a, Vec<String>> {
        Box::pin(core::future::ready(Vec::new()))
    }

    /// The parties after this one, in one order; nothing where they cannot be listed.
    fn parties_after<'a>(&'a self, _after: &'a str, _most: i64) -> Later<'a, Option<Vec<String>>> {
        Box::pin(core::future::ready(None))
    }

    /// `party.SetStatus` to `restricted` (`RSK-066`). Whether it is done.
    fn restrict_party<'a>(&'a self, _party: &'a str) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }
}
