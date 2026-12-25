// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module reads of the settings of its cell. A value that cannot be told is `None`,
//! and what depends on it is refused.

use crate::{ReachCalendar, ReachDirection};

/// The settings of the cell that decide on USSD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UssdSettings {
    /// `ussd.channelAllowed` of the country pack.
    pub channel_allowed: bool,
    /// `reach.ussdEnabled`.
    pub enabled: bool,
    /// `ussd.optInRequired` of the country pack.
    pub opt_in_required: bool,
    /// `reach.ussdSessionLimit` in seconds.
    pub session_limit_seconds: u32,
}

/// One entry of `languages.entries` (`reach.md` §2.1). The first one is the first language of
/// the institution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageEntry {
    /// BCP 47 code.
    pub code: String,
    /// Script, such as `latn`.
    pub script: String,
    /// Direction of writing.
    pub direction: ReachDirection,
    /// The language from which a missing text is taken.
    pub parent: Option<String>,
    /// Whether it is binding for legal texts.
    pub binding: bool,
    /// The calendar that is shown.
    pub calendar: ReachCalendar,
    /// How numbers, dates, hours and phone numbers are written.
    pub formats: crate::format::Formats,
}

/// Where the module reads its settings.
pub trait Configuration: Send + Sync {
    /// The present settings of USSD; `None` if they cannot be told.
    fn ussd(&self) -> Option<UssdSettings>;
    /// `languages.entries`; `None` if they cannot be told.
    fn languages(&self) -> Option<Vec<LanguageEntry>>;
}
