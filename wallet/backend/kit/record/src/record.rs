// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One record, every field with its class.

use aws_lc_rs::hmac;
use kit_class::{Class, Secret};
use kit_contract::{EntityRef, Module, Operation};
use kit_errors::Code;
use proofs::{Object, Value};

use crate::field::{Entity, Number, Outcome, TraceBytes, hex, text, told};
use crate::{Signal, Told};

/// The most IDs that a record names; above that it names their number.
pub const MOST_SUBJECTS: usize = 20;

/// The kind of a record (proofs §11.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The instance started.
    Start,
    /// The instance stops.
    Stop,
    /// A call that was carried out.
    Call,
    /// A call that was refused.
    Denied,
    /// A read of personal data.
    Read,
    /// A change.
    Change,
    /// A use of a key.
    Key,
    /// A permit.
    Permit,
    /// A call to outside.
    Outside,
    /// An action of staff.
    Staff,
    /// A change of configuration.
    Config,
    /// Something a part noticed.
    Signal,
    /// A decoy was touched.
    Decoy,
}

impl Kind {
    /// The word of the contract.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Call => "call",
            Self::Denied => "denied",
            Self::Read => "read",
            Self::Change => "change",
            Self::Key => "key",
            Self::Permit => "permit",
            Self::Outside => "outside",
            Self::Staff => "staff",
            Self::Config => "config",
            Self::Signal => "signal",
            Self::Decoy => "decoy",
        }
    }
}

/// What was done: an operation, a job, a signal or the program itself. Every one is fixed when
/// the program is built.
#[derive(Clone, Copy, Debug)]
pub enum Op {
    /// A declared operation.
    Operation(&'static Operation),
    /// A job or an event, by its name: lower-case words with dots, without a digit.
    Job(&'static str),
    /// A signal of security §5.
    Signal(Signal),
}

impl Op {
    /// A job or event.
    #[must_use]
    pub const fn job(name: &'static str) -> Self {
        Self::Job(name)
    }

    fn name(self) -> Option<&'static str> {
        let word = |byte: u8| byte.is_ascii_alphabetic() || byte == b'.' || byte == b'_';
        match self {
            Self::Operation(operation) => Some(operation.full_name),
            Self::Job(name) => {
                let sound = !name.is_empty() && name.len() <= 80 && name.bytes().all(word);
                sound.then_some(name)
            }
            Self::Signal(signal) => Some(signal.code()),
        }
    }
}

/// The other side of a call.
#[derive(Clone, Copy, Debug, Default)]
pub enum Peer {
    /// Nobody.
    #[default]
    Nobody,
    /// A module.
    Module(Module),
    /// A program of the module map or of the edge.
    Part(&'static str),
}

impl Peer {
    /// The program with this name; nothing for a name that no module map holds.
    #[must_use]
    pub fn part(name: &str) -> Option<Self> {
        part_word(name).map(Self::Part)
    }
}

const EDGES: [&str; 5] = ["api", "ussd", "business", "portal", "callback"];

/// The word of a program, from the closed list.
pub(crate) fn part_word(name: &str) -> Option<&'static str> {
    let hosts = Module::ALL.iter().flat_map(|module| module.parts());
    hosts
        .chain(EDGES.iter())
        .find(|word| **word == name)
        .copied()
}

/// The registered purpose of a read of personal data.
#[derive(Clone, Copy, Debug)]
pub struct Purpose(&'static str);

impl Purpose {
    /// A purpose of this module; nothing for any other text.
    #[must_use]
    pub fn of(module: Module, name: &str) -> Option<Self> {
        let found = module.purposes().iter().find(|own| **own == name);
        found.map(|own| Self(own))
    }
}

/// An internet address as a keyed hash: the address itself never stands in a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keyed([u8; 32]);

/// The key of those hashes.
pub struct AddressKey(hmac::Key);

impl AddressKey {
    /// The key from its secret bytes.
    #[must_use]
    pub fn new(secret: &Secret<[u8; 32]>) -> Self {
        Self(hmac::Key::new(
            hmac::HMAC_SHA256,
            secret.reveal_for(&Hashing),
        ))
    }

    /// The mark of an address.
    #[must_use]
    pub fn mark(&self, address: &str) -> Keyed {
        let tag = hmac::sign(&self.0, address.as_bytes());
        let mut mark = [0; 32];
        for (into, from) in mark.iter_mut().zip(tag.as_ref()) {
            *into = *from;
        }
        Keyed(mark)
    }
}

struct Hashing;

impl kit_class::Purpose for Hashing {
    fn name(&self) -> &'static str {
        "address_hash"
    }
}

/// The IDs that a record concerns.
#[derive(Clone, Debug, Default)]
pub(crate) struct Subjects(Vec<EntityRef>);

told!(Kind, Internal, |kind| Some(text(kind.word())));
told!(Op, Internal, |op| op.name().map(text));
told!(Peer, Internal, |peer| Some(text(match peer {
    Peer::Nobody => "none",
    Peer::Module(module) => module.name(),
    Peer::Part(word) => word,
})));
told!(Purpose, Internal, |purpose| Some(text(purpose.0)));
told!(Keyed, Internal, |keyed| Some(text(hex(&keyed.0))));
told!(Subjects, Internal, |subjects| {
    let ids = &subjects.0;
    let listed = !ids.is_empty() && ids.len() <= MOST_SUBJECTS;
    listed.then(|| Value::List(ids.iter().map(ToString::to_string).collect()))
});

/// Declares the struct of a record. A field without a class does not match and so does not
/// compile; a class other than that of its type, or one above internal, does not either.
macro_rules! classed {
    ($(#[$doc:meta])* pub struct $name:ident { $($field:ident: $type:ty => $class:ident,)+ }) => {
        $(#[$doc])*
        #[derive(Clone, Debug)]
        pub struct $name {
            $($field: $type,)+
        }

        $(
            const _: () = assert!(
                matches!(<$type as Told>::CLASS, Class::$class)
                    && matches!(Class::$class, Class::Public | Class::Internal),
                "a record holds only the classes public and internal"
            );
        )+

        impl $name {
            /// Puts every field into the body.
            pub(crate) fn put_fields(&self, body: &mut Object) -> Option<()> {
                $(
                    if let Some(value) = self.$field.told() {
                        body.put(stringify!($field), value).ok()?;
                    }
                )+
                Some(())
            }
        }
    };
}

classed! {
    /// What a part did. It is built from IDs, codes, sizes and closed lists only.
    pub struct Record {
        kind: Kind => Internal,
        op: Op => Internal,
        peer: Peer => Internal,
        principal: Option<Entity> => Internal,
        subjects: Subjects => Internal,
        number: Option<Number> => Internal,
        purpose: Option<Purpose> => Internal,
        result: Option<Outcome> => Internal,
        size: Option<Number> => Internal,
        trace: Option<TraceBytes> => Internal,
        source: Option<Keyed> => Internal,
    }
}

impl Record {
    /// A record of a kind about what was done.
    #[must_use]
    pub fn new(kind: Kind, op: Op) -> Self {
        Self {
            kind,
            op,
            peer: Peer::Nobody,
            principal: None,
            subjects: Subjects::default(),
            number: None,
            purpose: None,
            result: None,
            size: None,
            trace: None,
            source: None,
        }
    }

    /// A signal.
    #[must_use]
    pub fn signal(signal: Signal) -> Self {
        Self::new(Kind::Signal, Op::Signal(signal))
    }

    /// The kind.
    #[must_use]
    pub const fn kind(&self) -> Kind {
        self.kind
    }

    /// With the other side.
    #[must_use]
    pub fn peer(mut self, peer: Peer) -> Self {
        self.peer = peer;
        self
    }

    /// With the ID of who did it.
    #[must_use]
    pub fn principal(mut self, id: EntityRef) -> Self {
        self.principal = Some(Entity(id));
        self
    }

    /// With one more ID that is concerned.
    #[must_use]
    pub fn subject(mut self, id: EntityRef) -> Self {
        self.subjects.0.push(id);
        let all = self.subjects.0.len();
        self.number = (all > MOST_SUBJECTS).then(|| Number(u64::try_from(all).unwrap_or(u64::MAX)));
        self
    }

    /// With the purpose of a read.
    #[must_use]
    pub fn purpose(mut self, purpose: Purpose) -> Self {
        self.purpose = Some(purpose);
        self
    }

    /// With the code of the result.
    #[must_use]
    pub fn result(mut self, code: Code) -> Self {
        self.result = Some(Outcome(code));
        self
    }

    /// With bytes, rows or the count in the window of a signal.
    #[must_use]
    pub fn size(mut self, size: u64) -> Self {
        self.size = Some(Number(size));
        self
    }

    /// With the trace ID.
    #[must_use]
    pub fn trace(mut self, trace: [u8; 16]) -> Self {
        self.trace = Some(TraceBytes(trace));
        self
    }

    /// With the keyed hash of the internet address.
    #[must_use]
    pub fn source(mut self, address: Keyed) -> Self {
        self.source = Some(address);
        self
    }

    /// Whether a trace ID is given.
    pub(crate) const fn traced(&self) -> bool {
        self.trace.is_some()
    }

    /// Whether the name of what was done can be told.
    pub(crate) fn sound(&self) -> bool {
        self.op.name().is_some()
    }
}
