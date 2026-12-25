// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The scenarios of §9.1 and §9.2.

/// What a scenario does (§9.1, §9.2). One that is not here cannot be installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
    /// Correct and immediate.
    Normal,
    /// Correct after three seconds.
    Slow,
    /// Never answers; nothing is executed.
    Silent,
    /// Executes, then breaks the connection.
    LoseAnswer,
    /// Accepted, finished five seconds later with a callback.
    LaterDone,
    /// Accepted, refused five seconds later with a callback.
    LaterRefused,
    /// Refused with the first code of the type.
    Refuse,
    /// The final callback three times.
    RepeatCallback,
    /// One minor unit more in answer, callback and enquiry.
    WrongAmount,
    /// Busy twice, then normal.
    Busy,
    /// The connection is refused twice, then it works.
    RefuseConnection,
    /// A code that no table knows.
    UnmappedCode,
    /// Executes and answers what cannot be read.
    Garbled,
    /// Accepted and executed, no callback.
    Forget,
    /// Executes and answers "refused".
    SaysRefused,
    /// Answers "done" and has executed nothing.
    SaysDone,
    /// Answers with the reference of another payment.
    OtherReference,
    /// An answer of 100 MB.
    HostileContent,
    /// Answer, enquiry and callback give different results.
    Contradicts,
    /// Answers with another name at the name check.
    OtherName,
    /// Executes and answers that it has the reference already.
    Duplicate,
    /// Refuses the credential with status 401.
    Unauthorised,
    /// Answers status 429 and executes nothing.
    TooMany,
    /// Executes and answers status 500.
    ServerError,
    /// Executes and sends the answer one byte a second.
    Trickles,
}

impl Scenario {
    /// The scenario of a special value (§9.3).
    #[must_use]
    pub const fn numbered(number: u8) -> Option<Self> {
        Some(match number {
            0 => Self::Normal,
            1 => Self::Slow,
            2 => Self::Silent,
            3 => Self::LoseAnswer,
            4 => Self::LaterDone,
            5 => Self::LaterRefused,
            6 => Self::Refuse,
            7 => Self::RepeatCallback,
            10 => Self::WrongAmount,
            11 => Self::Busy,
            12 => Self::RefuseConnection,
            13 => Self::UnmappedCode,
            14 => Self::Garbled,
            15 => Self::Forget,
            _ => return None,
        })
    }

    /// How often it acts before the request is handled normally.
    pub(crate) const fn passing(self) -> Option<u32> {
        match self {
            Self::Busy | Self::RefuseConnection => Some(2),
            _ => None,
        }
    }
}
