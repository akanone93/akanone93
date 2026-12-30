// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The classes of errors.

/// The class of an error: what kind of refusal a caller sees before reading the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    /// The request is malformed or a value is not allowed.
    InvalidArgument,
    /// No valid sign-in, assertion or signature.
    Unauthenticated,
    /// Signed in, but not allowed.
    PermissionDenied,
    /// Does not exist, or the caller may not know that it exists.
    NotFound,
    /// The entity was changed meanwhile.
    Aborted,
    /// A duplicate.
    AlreadyExists,
    /// Understood, but refused by a rule.
    FailedPrecondition,
    /// Too many requests.
    ResourceExhausted,
    /// A dependency is not available; nothing was changed.
    Unavailable,
    /// No answer in time; the state must be read again.
    DeadlineExceeded,
    /// A fault of the program. The table of the errors contract has no row for it.
    Internal,
}

impl Class {
    /// Every class.
    pub const ALL: [Self; 11] = [
        Self::InvalidArgument,
        Self::Unauthenticated,
        Self::PermissionDenied,
        Self::NotFound,
        Self::Aborted,
        Self::AlreadyExists,
        Self::FailedPrecondition,
        Self::ResourceExhausted,
        Self::Unavailable,
        Self::DeadlineExceeded,
        Self::Internal,
    ];

    /// The status of the plain HTTP interface.
    #[must_use]
    pub const fn http(self) -> u16 {
        match self {
            Self::InvalidArgument => 400,
            Self::Unauthenticated => 401,
            Self::PermissionDenied => 403,
            Self::NotFound => 404,
            Self::Aborted | Self::AlreadyExists => 409,
            Self::FailedPrecondition => 422,
            Self::ResourceExhausted => 429,
            Self::Internal => 500,
            Self::Unavailable => 503,
            Self::DeadlineExceeded => 504,
        }
    }

    /// The code of the Connect protocol.
    #[must_use]
    pub const fn connect(self) -> &'static str {
        match self {
            Self::InvalidArgument => "invalid_argument",
            Self::Unauthenticated => "unauthenticated",
            Self::PermissionDenied => "permission_denied",
            Self::NotFound => "not_found",
            Self::Aborted => "aborted",
            Self::AlreadyExists => "already_exists",
            Self::FailedPrecondition => "failed_precondition",
            Self::ResourceExhausted => "resource_exhausted",
            Self::Internal => "internal",
            Self::Unavailable => "unavailable",
            Self::DeadlineExceeded => "deadline_exceeded",
        }
    }

    /// The class with this code of the Connect protocol.
    #[must_use]
    pub fn from_connect(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|class| class.connect() == code)
    }
}
