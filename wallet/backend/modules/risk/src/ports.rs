// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The questions to the parts around the module. What is not joined yet refuses.

use core::future::Future;
use core::pin::Pin;
use std::sync::Arc;

use crate::fraud_register::ReportedAccount;
use crate::release::RuleVersion;
use crate::rules::Catalog;
use crate::screen::{Person, ScreenAnswer};
use crate::{RiskConfirmation, Settings};

/// A call to another part that takes time.
pub type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What the module asks of the parts around it. Whatever is not supplied is refused or unknown.
pub trait Ports: Send + Sync {
    /// The present settings.
    fn settings(&self) -> Arc<Settings>;

    /// The members of staff whom this one leads, directly or through others; `None` if not
    /// known, and then no case of the kind `insider` is worked on or opened.
    fn led_by<'a>(&'a self, _staff: &'a str) -> Later<'a, Option<Vec<String>>> {
        Box::pin(core::future::ready(None))
    }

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

    /// Staff are to be told that not all parties were compared with a new list in time
    /// (`RSK-064`).
    fn rescreen_late(&self) {}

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

    /// Staff are to be told that the report of a confirmed fraud is due (`RSK-104`).
    fn fraud_report_due(&self, _case: &str, _due_at: &str) {}

    /// Enters an account in the register of reported accounts and returns the reference of the
    /// entry; nothing without an answer, and then the same is asked again (`RSK-111`).
    fn enter_reported<'a>(&'a self, _account: &'a ReportedAccount) -> Later<'a, Option<String>> {
        Box::pin(core::future::ready(None))
    }
    /// Takes the report of an account back. Whether the register has done it.
    fn withdraw_reported<'a>(&'a self, _account: &'a ReportedAccount) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }
    /// Staff are to be told that the register has not heard of this entry in time.
    fn fraud_register_late(&self, _entry: &str) {}
    /// Staff are to be told that the report of this entry was taken back, so that the person
    /// learns it. Whether it was done.
    fn report_taken_back<'a>(&'a self, _entry: &'a str) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }
    /// The security signal to the watch: these decisions differ from their recalculation
    /// (`RSK-110`).
    fn decisions_differ(&self, _decisions: &[String]) {}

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

    /// The classes of a party for its rating (§18); nothing where they cannot be read.
    fn profile<'a>(&'a self, _party: &'a str) -> Later<'a, Option<crate::Profile>> {
        Box::pin(core::future::ready(None))
    }

    /// Tells the authorised group that a report of suspicion waits, at 50% and at 80% of
    /// `risk.reportDeadline` (`RSK-083`). Whether it was done.
    fn tell_authorised<'a>(&'a self, _report: &'a str, _most: bool) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }

    /// Keeps a text in the vault and returns its reference; nothing where it cannot.
    fn keep_text<'a>(
        &'a self,
        _owner: &'a str,
        _text: &'a kit_contract::PersonalText,
    ) -> Later<'a, Option<String>> {
        Box::pin(core::future::ready(None))
    }

    /// Checks the content of a file and keeps it; nothing where it is not taken (`WLT-1710`).
    fn keep_file<'a>(
        &'a self,
        _owner: &'a str,
        _file: &'a crate::RiskFilePart,
    ) -> Later<'a, Option<String>> {
        Box::pin(core::future::ready(None))
    }

    /// One part of a kept file.
    fn read_file<'a>(
        &'a self,
        _reference: &'a str,
        _position: u32,
    ) -> Later<'a, Option<crate::RiskFilePart>> {
        Box::pin(core::future::ready(None))
    }

    /// The person who reported, for an open report of `trust` about this movement that
    /// this confirmation of theirs approves (`RSK-098`).
    fn reported<'a>(
        &'a self,
        _report: &'a str,
        _movement: &'a str,
        _confirmation: &'a crate::RiskConfirmation,
    ) -> Later<'a, Option<String>> {
        Box::pin(core::future::ready(None))
    }

    /// The holder of this wallet where it is a person, and no shop, outlet, company or
    /// institution.
    fn receiver_of<'a>(&'a self, _wallet: &'a str) -> Later<'a, Option<String>> {
        Box::pin(core::future::ready(None))
    }

    /// Restricts an amount of the wallet until this time, at most what is available, and
    /// returns what was restricted. The same ID again changes the one restriction.
    fn restrict_amount<'a>(
        &'a self,
        _restriction: &'a str,
        _wallet: &'a str,
        _amount: i64,
        _until: kit_ids::Instant,
    ) -> Later<'a, Option<i64>> {
        Box::pin(core::future::ready(None))
    }

    /// Ends a restriction; also true where there is none.
    fn free_amount<'a>(&'a self, _restriction: &'a str) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }

    /// `party.SetStatus` to `restricted` (`RSK-066`). Whether it is done.
    fn restrict_party<'a>(&'a self, _party: &'a str) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }
}
