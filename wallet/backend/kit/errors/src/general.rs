// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The general errors, which every module may return.

use core::error::Error;
use core::fmt;
use core::time::Duration;

use crate::codes::general::General;
use crate::{Class, ModuleError, Registered, Retry, Statement};

/// A general error with everything stated once for all modules. The fault of a program,
/// `WLT-0001`, is built with [`crate::Failure::internal`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeneralError {
    /// A field is missing, malformed or out of range.
    InvalidRequest {
        /// The field as the interface names it.
        field: &'static str,
    },
    /// No valid principal.
    NotAuthenticated,
    /// The entity does not exist or belongs to someone else.
    NotFound,
    /// The principal lacks the right, role or feature.
    NotAllowed,
    /// The version sent is no longer current.
    ChangedMeanwhile,
    /// An idempotency key was used with other content.
    KeyReused,
    /// The first request with this key has not finished.
    StillRunning {
        /// When to ask again.
        after: Duration,
    },
    /// A rate limit was reached.
    TooManyRequests {
        /// When the next request is accepted.
        after: Duration,
    },
    /// A dependency is down and nothing was changed.
    DependencyUnavailable {
        /// When to try again.
        after: Duration,
    },
    /// The request ran out of time and cannot have moved money. After money may have moved, only
    /// [`crate::Unresolved`] is right.
    DeadlineExceeded,
    /// The approval is missing or too weak.
    ApprovalRequired,
    /// The institution has switched the feature off.
    FeatureDisabled,
    /// The institution or the installation is in maintenance.
    Maintenance {
        /// When it is expected to end.
        after: Duration,
    },
    /// The device does not reach the integrity level needed.
    AssuranceTooLow,
    /// A second person must approve; the request has been recorded.
    StaffApprovalPending,
    /// The service level of the cell does not allow the operation.
    ReducedService,
    /// A stop order applies.
    StoppedForSafety,
}

const fn stated(code: General, class: Class, retry: Retry) -> Statement<General> {
    Statement {
        code,
        class,
        retry,
        next_step: None,
    }
}

pub(crate) const INTERNAL: Statement<General> =
    stated(General::INTERNAL, Class::Internal, Retry::No);

/// The one answer for every refused pass, statement, permit or certificate.
pub(crate) const APPROVAL_REQUIRED: Statement<General> = stated(
    General::APPROVAL_REQUIRED,
    Class::PermissionDenied,
    Retry::No,
);

impl ModuleError for GeneralError {
    type Code = General;

    fn statement(&self) -> Statement<General> {
        use Class as C;
        use General as G;
        let no = Retry::No;
        let new = Retry::NewIntention;
        match *self {
            Self::InvalidRequest { field } => {
                stated(G::invalid_request(field), C::InvalidArgument, no)
            }
            Self::NotAuthenticated => stated(G::NOT_AUTHENTICATED, C::Unauthenticated, no),
            Self::NotFound => stated(G::NOT_FOUND, C::NotFound, no),
            Self::NotAllowed => stated(G::NOT_ALLOWED, C::PermissionDenied, no),
            Self::ChangedMeanwhile => stated(G::CHANGED_MEANWHILE, C::Aborted, new),
            Self::KeyReused => stated(G::KEY_REUSED, C::AlreadyExists, new),
            Self::StillRunning { after } => {
                stated(G::STILL_RUNNING, C::Aborted, Retry::After(after))
            }
            Self::TooManyRequests { after } => stated(
                G::TOO_MANY_REQUESTS,
                C::ResourceExhausted,
                Retry::After(after),
            ),
            Self::DependencyUnavailable { after } => stated(
                G::DEPENDENCY_UNAVAILABLE,
                C::Unavailable,
                Retry::After(after),
            ),
            Self::DeadlineExceeded => stated(G::DEADLINE_EXCEEDED, C::DeadlineExceeded, no),
            Self::ApprovalRequired => APPROVAL_REQUIRED,
            Self::FeatureDisabled => stated(G::FEATURE_DISABLED, C::FailedPrecondition, no),
            Self::Maintenance { after } => {
                stated(G::MAINTENANCE, C::Unavailable, Retry::After(after))
            }
            Self::AssuranceTooLow => stated(G::ASSURANCE_TOO_LOW, C::PermissionDenied, no),
            Self::StaffApprovalPending => {
                stated(G::STAFF_APPROVAL_PENDING, C::FailedPrecondition, no)
            }
            Self::ReducedService => stated(G::REDUCED_SERVICE, C::Unavailable, no),
            Self::StoppedForSafety => stated(G::STOPPED_FOR_SAFETY, C::FailedPrecondition, no),
        }
    }
}

impl fmt::Display for GeneralError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = Registered::from(self.statement().code).code();
        write!(f, "{code} {}", code.reason())
    }
}

impl Error for GeneralError {}
