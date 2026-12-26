// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings the module reads.

use crate::{AgentPayoutRhythm, Kind};
use kit_ids::Instant;

/// The settings and classes that the configuration holds.
#[derive(Clone, Debug)]
pub struct Values {
    /// The classes of agents.
    pub classes: Vec<Class>,
    /// `agent.oneInstitution`.
    pub one_institution: bool,
    /// The version of the contract that is offered now.
    pub contract_version: String,
    /// `agent.passMark`, in percent.
    pub pass_mark: u32,
    /// `agent.testAttempts`.
    pub test_attempts: u32,
    /// `agent.testWait`, in seconds.
    pub test_wait_seconds: i64,
    /// `agent.trainingValidity`, in seconds.
    pub training_validity_seconds: i64,
    /// `agent.activationDeadline`, in seconds.
    pub activation_deadline_seconds: i64,
    /// `agent.maxDistance`, in metres.
    pub max_distance_metres: u32,
    /// `agent.maxLocationAge`, in seconds.
    pub max_location_age_seconds: i64,
    /// `agent.maxAccuracy`, in metres.
    pub max_accuracy_metres: u32,
    /// `agent.ussdCashServices`.
    pub ussd_cash_services: bool,
    /// `agent.pauseMax`, in seconds.
    pub pause_max_seconds: i64,
    /// `agent.floatHistoryDays`.
    pub float_history_days: u32,
    /// `agent.floatLowDays`, in tenths of a day.
    pub float_low_tenths: u32,
    /// `agent.floatLowMinimum`, in minor units.
    pub float_low_minimum: i64,
    /// `agent.floatRearm`, in percent.
    pub float_rearm_percent: u32,
    /// The currency of the float.
    pub currency: String,
    /// `agent.trainingReminder`, in seconds.
    pub training_reminder_seconds: i64,
    /// `agent.classNotice`, in seconds.
    pub class_notice_seconds: i64,
    /// The dated changes by which a class loses services. `classes` names what the class
    /// offered before them.
    pub narrowings: Vec<Narrowing>,
    /// Whether the institution offers float loans.
    pub float_loans: bool,
    /// `agent.differenceAlert`, in minor units.
    pub difference_alert: i64,
    /// `agent.shiftMax`, in seconds.
    pub shift_max_seconds: i64,
    /// What the local time of the country is ahead of UTC.
    pub utc_offset_seconds: i64,
    /// `money.cashStep` of the currency, in minor units.
    pub cash_step_minor: i64,
    /// `agent.payerIdThreshold`, in minor units.
    pub payer_id_threshold: i64,
    /// `agent.cashOutIdThreshold`, in minor units.
    pub cash_out_id_threshold: i64,
    /// `agent.lookupsPerHour`.
    pub lookups_per_hour: u32,
    /// `agent.selfDealingLimit`, in minor units.
    pub self_dealing_limit: i64,
    /// `agent.handoverTimeout`, in seconds.
    pub handover_timeout_seconds: i64,
    /// `agent.handoverAnswerLimit`, in seconds.
    pub handover_answer_seconds: i64,
    /// `agent.rebalanceRadius`, in metres.
    pub rebalance_radius_metres: u32,
    /// `agent.rebalanceLifetime`, in seconds.
    pub rebalance_lifetime_seconds: i64,
    /// `agent.rebalanceOpenMax`.
    pub rebalance_open_max: u32,
    /// `agent.cashClassThresholds`, in minor units: below the first the finder says `no`,
    /// below the second `limited`.
    pub cash_class_thresholds: (i64, i64),
    /// `agent.finderMax`.
    pub finder_max: u32,
    /// `agent.closedReports`.
    pub closed_reports: u32,
    /// `agent.visitInterval`, in seconds.
    pub visit_interval_seconds: i64,
    /// `agent.supervisionThresholds`.
    pub supervision: Supervision,
    /// `agent.ussdHistory`.
    pub ussd_history: u32,
}

/// `agent.supervisionThresholds`, each over the last 30 days; above it a case is opened.
#[derive(Clone, Copy, Debug)]
pub struct Supervision {
    /// Days without a completed service.
    pub inactive_days: u32,
    /// Share of failed payer codes, in percent.
    pub failed_code_percent: u32,
    /// The fewest codes from which a share says something.
    pub failed_code_minimum: u32,
    /// Complaints.
    pub complaints: u32,
    /// Refusals for the distance.
    pub distance_refusals: u32,
    /// Services outside the hours of the outlet.
    pub outside_hours: u32,
    /// Float that went out and came back within a day.
    pub round_trips: u32,
}

impl Values {
    /// Whether every value lies within the bounds of the document. Values outside are not used.
    #[must_use]
    pub fn within_bounds(&self) -> bool {
        (50..=100).contains(&self.pass_mark)
            && (1..=10).contains(&self.test_attempts)
            && (0..=604_800).contains(&self.test_wait_seconds)
            && (7_776_000..=63_072_000).contains(&self.training_validity_seconds)
            && (604_800..=15_552_000).contains(&self.activation_deadline_seconds)
            && (10..=500).contains(&self.max_distance_metres)
            && (30..=900).contains(&self.max_location_age_seconds)
            && (10..=500).contains(&self.max_accuracy_metres)
            && (900..=86_400).contains(&self.pause_max_seconds)
            && (7..=60).contains(&self.float_history_days)
            && (1..=50).contains(&self.float_low_tenths)
            && self.float_low_minimum >= 0
            && (5..=100).contains(&self.float_rearm_percent)
            && (604_800..=7_776_000).contains(&self.training_reminder_seconds)
            && (0..=5_184_000).contains(&self.class_notice_seconds)
            && self.difference_alert >= 0
            && (28_800..=86_400).contains(&self.shift_max_seconds)
            && (-50_400..=50_400).contains(&self.utc_offset_seconds)
            && self.cash_step_minor > 0
            && self.payer_id_threshold >= 0
            && self.cash_out_id_threshold >= 0
            && (10..=600).contains(&self.lookups_per_hour)
            && self.self_dealing_limit >= 0
            && (120..=3600).contains(&self.handover_timeout_seconds)
            && (3600..=259_200).contains(&self.handover_answer_seconds)
            && (500..=50_000).contains(&self.rebalance_radius_metres)
            && (1800..=172_800).contains(&self.rebalance_lifetime_seconds)
            && (1..=10).contains(&self.rebalance_open_max)
            && self.cash_class_thresholds.0 >= 0
            && self.cash_class_thresholds.0 < self.cash_class_thresholds.1
            && (10..=100).contains(&self.finder_max)
            && (2..=20).contains(&self.closed_reports)
            && (2_592_000..=63_072_000).contains(&self.visit_interval_seconds)
            && self.supervision.inactive_days > 0
            && (3..=10).contains(&self.ussd_history)
            && (1..=100).contains(&self.supervision.failed_code_percent)
            && self.supervision.failed_code_minimum > 0
    }
}

/// One class of agents.
#[derive(Clone, Debug)]
pub struct Class {
    /// The code.
    pub code: String,
    /// The services of the class.
    pub services: Vec<Kind>,
    /// The checks of the suitability record.
    pub checks: Vec<String>,
    /// The security deposit in minor units, where one is required.
    pub deposit_minor: Option<i64>,
    /// The area of a mobile class as corners in ten millionths of a degree, latitude first.
    pub area: Option<Vec<(i64, i64)>>,
    /// The rhythm of the commission payout.
    pub payout: AgentPayoutRhythm,
    /// The most outlets.
    pub max_outlets: u32,
    /// The most assistants.
    pub max_assistants: u32,
}

/// A dated change of a class that takes services away (AGT-013).
#[derive(Clone, Debug)]
pub struct Narrowing {
    /// The class.
    pub class_code: String,
    /// The services that end.
    pub services: Vec<Kind>,
    /// The date of the change.
    pub from: Instant,
}
