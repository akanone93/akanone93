// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One trace through all parts (`QLT-040`). Its ID is made here: nothing that comes from
//! outside becomes one, so nobody can join the requests of two persons.

use kit_contract::Operation;
use kit_errors::Code;
use kit_ids::{Instant, MovementId, Random};
use kit_request::Peer;
use serde_json::{Map, Value, json};

use crate::Sink;

fn drawn<const N: usize>(random: &dyn Random) -> [u8; N] {
    let mut bytes = [0; N];
    random.fill(&mut bytes);
    bytes
}

fn hex(bytes: &[u8]) -> String {
    use core::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        // Writing into a text cannot fail.
        let _ = write!(text, "{byte:02x}");
        text
    })
}

fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let digit = |b: &u8| b.is_ascii_digit() || (b'a'..=b'f').contains(b);
    if Some(text.len()) != N.checked_mul(2) || !text.as_bytes().iter().all(digit) {
        return None;
    }
    let mut bytes = [0; N];
    for (byte, pair) in bytes.iter_mut().zip(text.as_bytes().chunks(2)) {
        let pair = core::str::from_utf8(pair).ok()?;
        *byte = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(bytes)
}

/// The ID of a trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraceId([u8; 16]);

impl TraceId {
    /// The bytes, for the record of the watch.
    #[must_use]
    pub const fn bytes(self) -> [u8; 16] {
        self.0
    }

    /// The text of 32 hexadecimal digits.
    #[must_use]
    pub fn text(self) -> String {
        hex(&self.0)
    }

    /// The value of the cause in the database.
    #[must_use]
    pub const fn database(self) -> kit_db::Trace {
        kit_db::Trace::new(self.0)
    }
}

/// Where a part stands in a trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trace {
    id: TraceId,
    span: [u8; 8],
}

impl Trace {
    /// A new trace, for a request from outside, a job or an event.
    #[must_use]
    pub fn at_edge(random: &dyn Random) -> Self {
        Self {
            id: TraceId(drawn(random)),
            span: drawn(random),
        }
    }

    /// The trace of a call of another part, which its certificate has admitted. Nothing for a
    /// header of another form: the receiver then begins its own.
    #[must_use]
    pub fn from_part(_: &Peer, header: &str) -> Option<Self> {
        let (id, span) = header.split_once('-')?;
        let id: [u8; 16] = unhex(id)?;
        (id != [0; 16]).then_some(Self {
            id: TraceId(id),
            span: unhex(span)?,
        })
    }

    /// What goes with a call to another part, inside the seal.
    #[must_use]
    pub fn header(&self) -> String {
        format!("{}-{}", self.id.text(), hex(&self.span))
    }

    /// The ID.
    #[must_use]
    pub const fn id(&self) -> TraceId {
        self.id
    }

    /// A number for what the platform sees of a call; it differs for each call and says
    /// nothing of the trace.
    #[must_use]
    pub fn call_number(random: &dyn Random) -> String {
        hex(&drawn::<8>(random))
    }

    /// Begins a step below this one.
    #[must_use]
    pub fn step(&self, random: &dyn Random, step: Step, from: Instant) -> Span {
        Span {
            trace: Self {
                id: self.id,
                span: drawn(random),
            },
            parent: self.span,
            step,
            from,
            movement: None,
        }
    }
}

/// A system outside the parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    /// The key service.
    Keys,
    /// The program of a connector.
    Connector,
    /// The object store.
    Objects,
    /// The watch.
    Watch,
    /// The monitoring of the institution.
    Monitoring,
}

impl System {
    const fn word(self) -> &'static str {
        match self {
            Self::Keys => "keys",
            Self::Connector => "connector",
            Self::Objects => "objects",
            Self::Watch => "watch",
            Self::Monitoring => "monitoring",
        }
    }
}

/// What a step is, from a closed list.
#[derive(Clone, Copy, Debug)]
pub enum Step {
    /// A request that a part serves.
    Request(&'static Operation),
    /// A call to another part.
    Part(&'static Operation),
    /// A statement, by the name of its query.
    Database(&'static str),
    /// A call to outside.
    External(System),
    /// A job or an event, by its name.
    Job(&'static str),
}

impl Step {
    /// The statement of a query.
    #[must_use]
    pub const fn database<Q: kit_db::Query>() -> Self {
        Self::Database(Q::NAME)
    }

    /// A job or an event.
    #[must_use]
    pub const fn job(name: &'static str) -> Self {
        Self::Job(name)
    }

    fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::Request(operation) => ("request", operation.full_name),
            Self::Part(operation) => ("part", operation.full_name),
            Self::Database(query) => ("database", query),
            Self::External(system) => ("external", system.word()),
            Self::Job(name) => ("job", name),
        }
    }
}

/// A step that has begun.
#[derive(Debug)]
pub struct Span {
    trace: Trace,
    parent: [u8; 8],
    step: Step,
    from: Instant,
    movement: Option<MovementId>,
}

impl Span {
    /// Where the steps below this one stand.
    #[must_use]
    pub const fn trace(&self) -> Trace {
        self.trace
    }

    /// With the movement, by which the trace is found.
    #[must_use]
    pub const fn movement(mut self, movement: MovementId) -> Self {
        self.movement = Some(movement);
        self
    }

    /// Ends the step and hands it over.
    pub fn end(self, at: Instant, result: Option<Code>, sink: &dyn Sink) {
        let (kind, name) = self.step.words();
        let mut line = Map::new();
        let took = at.unix_millis().saturating_sub(self.from.unix_millis());
        let mut put = |key: &str, value: Value| line.insert(key.to_owned(), value);
        put("trace", json!(self.trace.id.text()));
        put("span", json!(hex(&self.trace.span)));
        put("parent", json!(hex(&self.parent)));
        put("kind", json!(kind));
        put("name", json!(name));
        put("start", json!(self.from.unix_millis()));
        put("ms", json!(took.max(0)));
        if let Some(code) = result {
            put("result", json!(code.to_string()));
        }
        if let Some(movement) = self.movement {
            put("movement", json!(movement.to_string()));
        }
        sink.offer(Value::Object(line).to_string());
    }
}
