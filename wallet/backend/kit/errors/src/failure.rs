// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A refusal of an operation.

use core::error::Error;
use core::fmt;

use crate::{Class, Code, ModuleError, Registered, Retry, Statement, Value, general};

type Cause = Box<dyn Error + Send + Sync + 'static>;

/// Where the cause of a refusal may go.
enum Record {
    Log(Cause),
    Watch { code: Code, cause: Cause },
}

/// The effect did not happen. The caller gets code, class, values and advice. The cause is for
/// the log only, and the cause of a refused proof for the watch only; neither appears in any
/// other output of this type.
pub struct Failure(Box<Parts>);

struct Parts {
    code: Code,
    class: Class,
    retry: Retry,
    values: Vec<(&'static str, Value)>,
    next_step: Option<&'static str>,
    record: Record,
}

/// The cause of a refusal that another module has made.
#[cfg(feature = "json")]
#[derive(Debug)]
struct Below;

#[cfg(feature = "json")]
impl fmt::Display for Below {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("another module refused")
    }
}

#[cfg(feature = "json")]
impl Error for Below {}

impl Failure {
    fn stated<C: Into<Registered>>(statement: Statement<C>, record: Record) -> Self {
        let registered = statement.code.into();
        Self(Box::new(Parts {
            code: registered.code(),
            class: statement.class,
            retry: statement.retry,
            values: registered.values(),
            next_step: statement.next_step,
            record,
        }))
    }

    /// The refusal of another module, whose program has the cause.
    #[cfg(feature = "json")]
    pub(crate) fn handed_on(
        code: Code,
        class: Class,
        retry: Retry,
        values: Vec<(&'static str, Value)>,
    ) -> Self {
        Self(Box::new(Parts {
            code,
            class,
            retry,
            values,
            next_step: None,
            record: Record::Log(Box::new(Below)),
        }))
    }

    /// An unexpected fault, `WLT-0001`. The cause goes to the log.
    #[must_use]
    pub fn internal(cause: impl Error + Send + Sync + 'static) -> Self {
        Self::stated(general::INTERNAL, Record::Log(Box::new(cause)))
    }

    /// A refused pass, statement, permit or certificate, `WLT-0012`. The caller does not learn
    /// which check failed; the cause goes to the watch.
    #[must_use]
    pub fn proof_refused(cause: impl Error + Send + Sync + 'static) -> Self {
        let code = Registered::from(general::APPROVAL_REQUIRED.code).code();
        let cause = Box::new(cause);
        Self::stated(general::APPROVAL_REQUIRED, Record::Watch { code, cause })
    }

    /// The code that the caller sees; `WLT-0012` in place of a code that only raises an alarm.
    #[must_use]
    pub fn code(&self) -> Code {
        self.0.code
    }

    /// The stable name of the code that the caller sees.
    #[must_use]
    pub fn reason(&self) -> &'static str {
        self.0.code.reason()
    }

    /// The class of the error.
    #[must_use]
    pub fn class(&self) -> Class {
        self.0.class
    }

    /// The advice on repeating.
    #[must_use]
    pub fn retry(&self) -> Retry {
        self.0.retry
    }

    /// The named values for the text.
    #[must_use]
    pub fn values(&self) -> &[(&'static str, Value)] {
        &self.0.values
    }

    /// The route or action that helps, if there is one.
    #[must_use]
    pub fn next_step(&self) -> Option<&'static str> {
        self.0.next_step
    }

    /// The cause, for the log only. Nothing if the cause is for the watch.
    #[must_use]
    pub fn log_cause(&self) -> Option<&(dyn Error + Send + Sync + 'static)> {
        match &self.0.record {
            Record::Log(cause) => Some(cause.as_ref()),
            Record::Watch { .. } => None,
        }
    }

    /// What the watch has to learn about a refused proof. It must go nowhere else.
    #[must_use]
    pub fn for_watch(&self) -> Option<WatchRecord<'_>> {
        match &self.0.record {
            Record::Log(_) => None,
            Record::Watch { code, cause } => Some(WatchRecord {
                code: *code,
                cause: cause.as_ref(),
            }),
        }
    }
}

/// The hidden side of a refused proof. It has neither `Debug` nor `Display`, so that it does not
/// slip into a log.
#[derive(Clone, Copy)]
pub struct WatchRecord<'a> {
    code: Code,
    cause: &'a (dyn Error + Send + Sync + 'static),
}

impl<'a> WatchRecord<'a> {
    /// The code that the module stated.
    #[must_use]
    pub fn code(self) -> Code {
        self.code
    }

    /// Which check failed.
    #[must_use]
    pub fn cause(self) -> &'a (dyn Error + Send + Sync + 'static) {
        self.cause
    }
}

impl<E: ModuleError> From<E> for Failure {
    /// A code that only raises an alarm is replaced by the general answer to a refused proof,
    /// together with class, advice, values and next step.
    fn from(error: E) -> Self {
        let statement = error.statement();
        let registered: Registered = statement.code.into();
        let code = registered.code();
        if code.is_alarm() {
            let cause = Box::new(error);
            return Self::stated(general::APPROVAL_REQUIRED, Record::Watch { code, cause });
        }
        let statement = Statement {
            code: registered,
            class: statement.class,
            retry: statement.retry,
            next_step: statement.next_step,
        };
        Self::stated(statement, Record::Log(Box::new(error)))
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.code(), self.reason())
    }
}

impl fmt::Debug for Failure {
    /// Leaves out cause and values.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Failure")
            .field("code", &format_args!("{}", self.code()))
            .field("reason", &self.reason())
            .field("class", &self.class())
            .field("retry", &self.retry())
            .finish_non_exhaustive()
    }
}

impl Error for Failure {}
