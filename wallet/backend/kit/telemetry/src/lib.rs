// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Traces, metrics and logs, for running the system and never for deciding about security
//! (`QLT-046`): this crate and `kit-record` know nothing of each other.
//!
//! - [`Trace`]: begins at the edge and travels between parts;
//! - [`Span`]: one step of it, named from a closed list;
//! - [`Logger`]: structured lines with closed events and typed values;
//! - [`Metrics`]: the metrics of quality §3 with bounded labels;
//! - [`Sink`]: where all of it goes, without ever holding up the work.
//!
//! No value of a person and no secret can be given to any of them:
//!
//! ```
//! // Verifies: QLT-042, SCR-161.
//! let field = kit_telemetry::Field::count(1);
//! ```
//!
//! ```compile_fail,E0308
//! // Verifies: QLT-042, SCR-161.
//! let field = kit_telemetry::Field::count(kit_class::Secret::new([7_u8; 32]));
//! ```
//!
//! ```compile_fail,E0308
//! // Verifies: QLT-042, SCR-161.
//! let field = kit_telemetry::Field::movement(kit_class::Personal::new("Abebe"));
//! ```
//!
//! ```compile_fail,E0308
//! // Verifies: QLT-042, SCR-161.
//! let step = kit_telemetry::Step::job(kit_class::Sensitive::new("471930582684"));
//! ```
//!
//! ```compile_fail,E0308
//! // Verifies: QLT-041, SCR-161.
//! fn label(metrics: &kit_telemetry::Metrics, value: kit_class::Personal<String>) {
//!     metrics.add(kit_telemetry::Metric::SigninResult, &[value, "ok"], 1);
//! }
//! ```

mod log;
mod metric;
mod sink;
mod trace;

pub use log::{Event, Field, Level, Logger};
pub use metric::{Label, Metric, MetricKind, Metrics, Vocabulary};
pub use sink::{Buffer, Sink};
pub use trace::{Span, Step, System, Trace, TraceId};
