// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module reads of the settings of its cell. A value that cannot be told is `None`,
//! and what depends on it is refused.

use kit_ids::CalendarDate;

use crate::{ReachCalendar, ReachContractType, ReachDirection};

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

/// `reach.islamicWindow`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offering {
    /// No product of a window.
    Off,
    /// Single products.
    Products,
    /// A whole window that a customer joins.
    Window,
}

/// The approval document of the board of scholars for a product.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardApproval {
    /// The reference of the document.
    pub reference: String,
    /// The day of the approval.
    pub date: CalendarDate,
    /// The last day on which it holds.
    pub expiry: CalendarDate,
}

/// One entry of `islamic.products` (`reach.md` §2.1): one product, one contract type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowProduct {
    /// The product code.
    pub code: String,
    /// Its contract type.
    pub contract: ReachContractType,
    /// The window it belongs to.
    pub window: String,
    /// The approval document; a product without one is not sold.
    pub approval: Option<BoardApproval>,
    /// Merchant categories that are refused.
    pub blocked_categories: Vec<String>,
}

/// The settings of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowSettings {
    /// What is offered.
    pub offering: Offering,
    /// The products.
    pub products: Vec<WindowProduct>,
    /// The merchant categories that are known; another one is refused for a window.
    pub categories: Vec<String>,
    /// Today at the institution.
    pub today: CalendarDate,
}

/// `reach.gapThreshold` and `reach.gapSample`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GapSettings {
    /// Points of success rate, 2 to 20.
    pub threshold_points: u8,
    /// Tries of a group, 50 to 10,000.
    pub sample: u32,
}

/// Where the module reads its settings.
pub trait Configuration: Send + Sync {
    /// The present settings of USSD; `None` if they cannot be told.
    fn ussd(&self) -> Option<UssdSettings>;
    /// `languages.entries`; `None` if they cannot be told.
    fn languages(&self) -> Option<Vec<LanguageEntry>>;
    /// `reach.islamicWindow` and `islamic.products`; `None` if they cannot be told.
    fn window(&self) -> Option<WindowSettings>;
    /// The settings of the daily check of access; `None` if they cannot be told.
    fn gap(&self) -> Option<GapSettings>;
}
