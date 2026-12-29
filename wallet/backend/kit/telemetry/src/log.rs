// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Structured logs (`QLT-042`): a closed list of events and typed values, never a text.

use std::sync::Arc;
use std::time::Duration;

use kit_contract::{Module, Operation};
use kit_errors::Code;
use kit_ids::{Instant, InstitutionId, MovementId};
use serde_json::{Map, Value, json};

use crate::{Sink, Trace};

/// How much a line asks for attention.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Normal.
    Info,
    /// Somebody should look.
    Warning,
    /// Something did not work.
    Error,
}

macro_rules! events {
    ($($name:ident = $word:literal, $level:ident;)+) => {
        /// What a line tells.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Event {
            $(
                #[doc = concat!("`", $word, "`.")]
                $name,
            )+
        }

        impl Event {
            const fn words(self) -> (&'static str, Level) {
                match self { $(Self::$name => ($word, Level::$level)),+ }
            }
        }
    };
}

events! {
    ProgramStarted = "program_started", Info;
    ProgramStopped = "program_stopped", Info;
    RequestDone = "request_done", Info;
    RequestRefused = "request_refused", Info;
    OutcomeUnknown = "outcome_unknown", Warning;
    CallFailed = "call_failed", Warning;
    AlertRaised = "alert_raised", Error;
    JobDone = "job_done", Info;
    JobLate = "job_late", Error;
    JobFailed = "job_failed", Error;
    DependencyDown = "dependency_down", Error;
    DependencyUp = "dependency_up", Info;
    LimitReached = "limit_reached", Warning;
    RecordsWaiting = "records_waiting", Warning;
    RecordFaulted = "record_faulted", Error;
    TelemetryDropped = "telemetry_dropped", Warning;
}

/// One value of a line. It is built from numbers, codes, IDs and fixed names only.
#[derive(Clone, Debug)]
pub struct Field(&'static str, Value);

impl Field {
    /// The operation.
    #[must_use]
    pub fn operation(operation: &'static Operation) -> Self {
        Self("operation", json!(operation.full_name))
    }

    /// The other module.
    #[must_use]
    pub fn module(module: Module) -> Self {
        Self("module", json!(module.name()))
    }

    /// The code of the result.
    #[must_use]
    pub fn result(code: Code) -> Self {
        Self("result", json!(code.to_string()))
    }

    /// How long it took.
    #[must_use]
    pub fn took(time: Duration) -> Self {
        let millis = u64::try_from(time.as_millis()).unwrap_or(u64::MAX);
        Self("ms", json!(millis))
    }

    /// What an alert is about: a word that the documents fix.
    #[must_use]
    pub fn about(word: &'static str) -> Self {
        Self("about", json!(word))
    }

    /// What customers notice of it: words of a register.
    #[must_use]
    pub fn effect(words: &'static str) -> Self {
        Self("effect", json!(words))
    }

    /// A count.
    #[must_use]
    pub fn count(count: u64) -> Self {
        Self("count", json!(count))
    }

    /// The movement concerned.
    #[must_use]
    pub fn movement(movement: MovementId) -> Self {
        Self("movement", json!(movement.to_string()))
    }
}

/// The logger of one program.
#[derive(Clone)]
pub struct Logger {
    module: Module,
    institution: InstitutionId,
    sink: Arc<dyn Sink>,
}

impl Logger {
    /// The logger of a module for an institution.
    #[must_use]
    pub fn new(module: Module, institution: InstitutionId, sink: Arc<dyn Sink>) -> Self {
        Self {
            module,
            institution,
            sink,
        }
    }

    /// Writes one line.
    pub fn log(&self, at: Instant, trace: &Trace, event: Event, fields: &[Field]) {
        let (word, level) = event.words();
        let level = match level {
            Level::Info => "info",
            Level::Warning => "warning",
            Level::Error => "error",
        };
        let mut line = Map::new();
        for Field(key, value) in fields {
            line.insert((*key).to_owned(), value.clone());
        }
        for (key, value) in [
            ("at", json!(at.unix_millis())),
            ("level", json!(level)),
            ("event", json!(word)),
            ("from", json!(self.module.name())),
            ("institution", json!(self.institution.to_string())),
            ("trace", json!(trace.id().text())),
        ] {
            line.insert(key.to_owned(), value);
        }
        self.sink.offer(Value::Object(line).to_string());
    }
}
