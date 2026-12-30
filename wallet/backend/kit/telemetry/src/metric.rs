// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The metrics of quality §3 (`QLT-041`). A label has only values that were named when the
//! program started, so the number of series is bounded and no value of a request becomes one.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

use kit_ids::CellId;

/// The value of every label that was not named.
const OTHER: &str = "other";
/// The longest value of a label.
const LONGEST: usize = 48;
/// The limits of the histograms, in ms.
const BUCKETS: [u64; 10] = [5, 10, 15, 25, 50, 100, 250, 1000, 5000, 30000];

/// A name of a label, as the table writes it.
pub type Label = &'static str;

/// How a metric counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetricKind {
    /// Only grows.
    Counter,
    /// A present value.
    Gauge,
    /// Times in buckets.
    Histogram,
}

macro_rules! metrics {
    ($($name:ident = $text:literal, $kind:ident, [$($label:literal),*];)+) => {
        /// The metrics of quality §3.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub enum Metric {
            $(
                #[doc = concat!("`", $text, "`.")]
                $name,
            )+
        }

        impl Metric {
            /// Every metric.
            pub const ALL: &'static [Self] = &[$(Self::$name),+];

            /// The name.
            #[must_use]
            pub const fn name(self) -> &'static str {
                match self { $(Self::$name => $text),+ }
            }

            /// How it counts.
            #[must_use]
            pub const fn kind(self) -> MetricKind {
                match self { $(Self::$name => MetricKind::$kind),+ }
            }

            /// Its labels, in their order.
            #[must_use]
            pub const fn labels(self) -> &'static [Label] {
                match self { $(Self::$name => &[$($label),*]),+ }
            }
        }
    };
}

metrics! {
    MovementFinalSeconds = "wallet_movement_final_seconds", Histogram, ["type", "route"];
    MovementResult = "wallet_movement_result_total", Counter, ["type", "route", "state", "reason"];
    MovementUnknown = "wallet_movement_unknown", Gauge, ["route", "age"];
    LedgerProofAge = "wallet_ledger_proof_age_seconds", Gauge, [];
    LedgerDifference = "wallet_ledger_difference", Gauge, [];
    SafeguardDifference = "wallet_safeguard_difference", Gauge, [];
    HoldAge = "wallet_hold_age_seconds", Gauge, [];
    ReconciliationOpen = "wallet_reconciliation_open", Gauge, ["source", "age"];
    ConnectorHealth = "wallet_connector_health", Gauge, ["connector"];
    SigninResult = "wallet_signin_result_total", Counter, ["method", "result"];
    QueueOldest = "wallet_queue_oldest_seconds", Gauge, ["queue"];
    EventLag = "wallet_event_lag_seconds", Gauge, ["subscriber"];
    GuardResult = "wallet_guard_result_total", Counter, ["exit", "result"];
    GuardSeconds = "wallet_guard_seconds", Histogram, [];
    CoverLag = "wallet_cover_lag_seconds", Gauge, [];
    ProgramAge = "wallet_program_age_seconds", Gauge, ["part"];
}

/// The values that each label may have: codes from the register and the configuration.
#[derive(Debug, Default)]
pub struct Vocabulary(BTreeMap<Label, BTreeSet<String>>);

impl Vocabulary {
    /// Names the values of a label. Nothing for a value that is not a short lower-case code, or
    /// that holds more than four digits in a row, as a number of a person would.
    #[must_use]
    pub fn with(mut self, label: Label, values: &[&str]) -> Option<Self> {
        let sound = |value: &str| {
            let allowed = |b: u8| b.is_ascii_alphanumeric() || b"_.-".contains(&b);
            let digits = value.split(|c: char| !c.is_ascii_digit()).map(str::len);
            !value.is_empty()
                && value.len() <= LONGEST
                && value.bytes().all(allowed)
                && digits.max().unwrap_or(0) <= 4
        };
        if !values.iter().all(|value| sound(value)) {
            return None;
        }
        let own = self.0.entry(label).or_default();
        own.extend(values.iter().map(|value| (*value).to_owned()));
        Some(self)
    }
}

#[derive(Clone)]
enum Series {
    Number(i64),
    Times {
        buckets: [u64; BUCKETS.len()],
        count: u64,
        sum: u64,
    },
}

/// The metrics of one cell.
pub struct Metrics {
    cell: CellId,
    vocabulary: Vocabulary,
    most: usize,
    series: Mutex<BTreeMap<(Metric, Vec<String>), Series>>,
}

fn seconds(millis: u64) -> String {
    let whole = millis.checked_div(1000).unwrap_or(0);
    let rest = millis.checked_rem(1000).unwrap_or(0);
    format!("{whole}.{rest:03}")
}

impl Metrics {
    /// Metrics with at most `most` series; further ones are counted under `other`.
    #[must_use]
    pub fn new(cell: CellId, vocabulary: Vocabulary, most: usize) -> Self {
        Self {
            cell,
            vocabulary,
            most,
            series: Mutex::default(),
        }
    }

    fn change(&self, metric: Metric, values: &[&str], change: impl FnOnce(&mut Series)) {
        let names = metric.labels();
        let known = |(place, name): (usize, &Label)| {
            let value = values.get(place).copied().unwrap_or(OTHER);
            let own = self.vocabulary.0.get(name);
            let listed = own.is_some_and(|own| own.contains(value));
            (if listed { value } else { OTHER }).to_owned()
        };
        let mut key: Vec<String> = names.iter().enumerate().map(known).collect();
        let mut series = self.series.lock().unwrap_or_else(PoisonError::into_inner);
        if series.len() >= self.most && !series.contains_key(&(metric, key.clone())) {
            key = names.iter().map(|_| OTHER.to_owned()).collect();
        }
        let empty = match metric.kind() {
            MetricKind::Histogram => Series::Times {
                buckets: [0; BUCKETS.len()],
                count: 0,
                sum: 0,
            },
            MetricKind::Counter | MetricKind::Gauge => Series::Number(0),
        };
        change(series.entry((metric, key)).or_insert(empty));
    }

    /// Adds to a counter; nothing for another kind of metric.
    pub fn add(&self, metric: Metric, labels: &[&str], amount: u32) {
        if metric.kind() == MetricKind::Counter {
            self.change(metric, labels, |series| {
                if let Series::Number(number) = series {
                    *number = number.saturating_add(i64::from(amount));
                }
            });
        }
    }

    /// Sets a gauge; nothing for another kind of metric.
    pub fn set(&self, metric: Metric, labels: &[&str], value: i64) {
        if metric.kind() == MetricKind::Gauge {
            self.change(metric, labels, |series| *series = Series::Number(value));
        }
    }

    /// Adds a time to a histogram; nothing for another kind of metric.
    pub fn observe(&self, metric: Metric, labels: &[&str], millis: u64) {
        if metric.kind() == MetricKind::Histogram {
            self.change(metric, labels, |series| {
                if let Series::Times {
                    buckets,
                    count,
                    sum,
                } = series
                {
                    for (bucket, limit) in buckets.iter_mut().zip(BUCKETS) {
                        *bucket = bucket.saturating_add(u64::from(millis <= limit));
                    }
                    *count = count.saturating_add(1);
                    *sum = sum.saturating_add(millis);
                }
            });
        }
    }

    /// Everything in the text form that Prometheus reads.
    #[must_use]
    pub fn export(&self) -> String {
        let series = self.series.lock().unwrap_or_else(PoisonError::into_inner);
        let cell = self.cell.to_string();
        let mut lines = Vec::new();
        for ((metric, values), one) in series.iter() {
            let name = metric.name();
            let mut labels = vec![format!("cell=\"{cell}\"")];
            let pairs = metric.labels().iter().zip(values);
            labels.extend(pairs.map(|(label, value)| format!("{label}=\"{value}\"")));
            let labels = labels.join(",");
            match one {
                Series::Number(number) => lines.push(format!("{name}{{{labels}}} {number}")),
                Series::Times {
                    buckets,
                    count,
                    sum,
                } => {
                    for (bucket, limit) in buckets.iter().zip(BUCKETS) {
                        let limit = seconds(limit);
                        lines.push(format!("{name}_bucket{{{labels},le=\"{limit}\"}} {bucket}"));
                    }
                    lines.push(format!("{name}_bucket{{{labels},le=\"+Inf\"}} {count}"));
                    lines.push(format!("{name}_sum{{{labels}}} {}", seconds(*sum)));
                    lines.push(format!("{name}_count{{{labels}}} {count}"));
                }
            }
        }
        lines.push(String::new());
        lines.join("\n")
    }
}
