// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Messages.
//!
//! Other modules see [`MessageApi`], its types and [`MessageError`]. The operations stand in
//! `docs/modules/messages.md`.

mod again;
mod bulk;
mod campaigns;
mod cards;
mod code;
mod content;
mod deliver;
mod documents;
mod effects;
mod fault;
mod fold;
mod gate;
mod inbox;
mod intake;
mod interface;
mod module;
mod personal;
mod ports;
mod prefs;
mod queries;
mod report;
mod rulebook;
mod seal;
mod send;
mod status;
mod tell;
mod templates;
mod texts;
mod words;

pub use interface::*;
pub use module::MessageModule;
pub use personal::PartFile;
pub use ports::{
    Answer, Audience, Book, Cards, Choice, Documents, FileFacts, Happening, Kind, Parcel, People,
    Provider, Reach, Rule, Silent, Standing, Step, Timing, Waiting, Words,
};
pub use rulebook::{BadRule, RuleBook};
pub use seal::Keys;
pub use templates::Finding;

pub(crate) use fault::Fault;

kit_db::module!(
    /// The storage of the module, to which its events and jobs belong.
    pub Storage = "message"
);

use kit_db::Migration;
use kit_errors::codes::messages::Messages as Codes;

/// The migrations of the module.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        120,
        "0120_messages",
        include_str!("../../../migrations/0120_messages.sql"),
    ),
    Migration::new(
        121,
        "0121_messages_delivery",
        include_str!("../../../migrations/0121_messages_delivery.sql"),
    ),
    Migration::new(
        122,
        "0122_messages_templates",
        include_str!("../../../migrations/0122_messages_templates.sql"),
    ),
    Migration::new(
        123,
        "0123_messages_preferences",
        include_str!("../../../migrations/0123_messages_preferences.sql"),
    ),
    Migration::new(
        124,
        "0124_messages_inbox",
        include_str!("../../../migrations/0124_messages_inbox.sql"),
    ),
    Migration::new(
        125,
        "0125_messages_campaigns",
        include_str!("../../../migrations/0125_messages_campaigns.sql"),
    ),
    Migration::new(
        126,
        "0126_messages_stop",
        include_str!("../../../migrations/0126_messages_stop.sql"),
    ),
    Migration::new(
        544,
        "0544_messages_parts",
        include_str!("../../../migrations/0544_messages_parts.sql"),
    ),
];

/// Every query, for the check against the migrated database.
pub const QUERIES: &[kit_db::Checked] = queries::ALL;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the module refuses. A refused request changes nothing.
    pub enum MessageError(Codes) {
        /// No rule, or no text in the approved text pack.
        TemplateUnknown = TEMPLATE_UNKNOWN, FailedPrecondition, No;
        /// Value missing or wrong type.
        PlaceholderInvalid = PLACEHOLDER_INVALID, FailedPrecondition, No;
        /// No address for an outside channel.
        NoChannel = NO_CHANNEL, FailedPrecondition, No;
        /// Too many codes for a number.
        CodeLimit { retry_at: kit_ids::Instant } = CODE_LIMIT, ResourceExhausted, No;
        /// A required notice would be switched off.
        ChoiceNotAllowed = CHOICE_NOT_ALLOWED, FailedPrecondition, No;
        /// Offer without consent.
        MarketingConsentMissing = MARKETING_CONSENT_MISSING, FailedPrecondition, No;
        /// Wrong, old or used up.
        EmailCodeInvalid = EMAIL_CODE_INVALID, FailedPrecondition, No;
        /// Missing or damaged file.
        DocumentUnavailable = DOCUMENT_UNAVAILABLE, FailedPrecondition, No;
        /// A code could not be handed over.
        DeliveryUnavailable = DELIVERY_UNAVAILABLE, Unavailable, NewIntention;
        /// Action not allowed in this state.
        CampaignState = CAMPAIGN_STATE, FailedPrecondition, No;
        /// Monthly budget used for bulk or offers.
        BudgetExhausted = BUDGET_EXHAUSTED, FailedPrecondition, No;
        /// Test to a number that is not of staff.
        TestRecipientNotStaff = TEST_RECIPIENT_NOT_STAFF, FailedPrecondition, No;
        /// Email records missing.
        DomainNotAuthenticated = DOMAIN_NOT_AUTHENTICATED, FailedPrecondition, No;
        /// Link in SMS or request for a secret.
        UnsafeText = UNSAFE_TEXT, FailedPrecondition, No;
        /// Limit reached, code, offer or closed party.
        NotSentAgain = NOT_SENT_AGAIN, FailedPrecondition, No;
    }
}

/// The checks that every implementation of [`MessageApi`] passes.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, MessageError, OPERATIONS};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, MessageError>(bench, OPERATIONS, CASES, &[]).await
    }
}
