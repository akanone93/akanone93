// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The reasons for which this crate refuses a text or a value.

use std::fmt;

use kit_money::NotAnInstant;

/// Why a text is not an identifier, number, date or time. Carries no part of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdError {
    /// Wrong prefix, length or character.
    Malformed,
    /// A check character or check digit does not fit: the person mistyped.
    Mistyped,
    /// A length outside the range that the form allows.
    Length,
    /// A time zone that the shipped time zone database does not know.
    UnknownZone,
}

impl fmt::Display for IdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Malformed => "the text does not have the required form",
            Self::Mistyped => "the text is mistyped",
            Self::Length => "the length is not allowed",
            Self::UnknownZone => "the time zone is not known",
        })
    }
}

impl std::error::Error for IdError {}

impl From<NotAnInstant> for IdError {
    fn from(_: NotAnInstant) -> Self {
        Self::Malformed
    }
}

/// Why a text read by a camera is refused. Carries no part of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeError {
    /// Longer than the limit of the reader.
    TooLong,
    /// Not one of the known forms.
    Unknown,
    /// A known form that this reader was not told to accept.
    NotAccepted,
    /// The code of a till that does not name this institution.
    OtherInstitution,
}

impl fmt::Display for CodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooLong => "the code is too long",
            Self::Unknown => "the code is not known",
            Self::NotAccepted => "the code is not accepted here",
            Self::OtherInstitution => "the code belongs to another institution",
        })
    }
}

impl std::error::Error for CodeError {}
