// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module asks of the modules that hold data (§16). The composition supplies it. An
//! answer that is missing is never a yes, and each call can be made again.

use kit_ids::{Instant, PartyId};

use crate::ports::Answer;

/// The retention categories of consent.md §16.
pub const CATEGORIES: [&str; 8] = [
    "identity_documents",
    "movements",
    "messages",
    "call_notes",
    "logs",
    "cases",
    "marketing",
    "location",
];

/// What happens to an item when its period has ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// The item is deleted.
    Delete,
    /// The party is taken out of it.
    Anonymise,
    /// The data of the party is erased.
    EraseParty,
}

impl Action {
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Delete => "delete",
            Self::Anonymise => "anonymise",
            Self::EraseParty => "erase_party",
        }
    }

    pub(crate) fn of(word: &str) -> Option<Self> {
        [Self::Delete, Self::Anonymise, Self::EraseParty]
            .into_iter()
            .find(|action| action.word() == word)
    }
}

/// The rule of one category as `configuration` has put it into force (§2.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionRule {
    /// A word of [`CATEGORIES`].
    pub category: String,
    /// How long an item is kept, in days; nothing where the pack gives none.
    pub period_days: Option<u32>,
    /// The event at which the period begins.
    pub start_event: Option<String>,
    /// What happens then.
    pub action: Option<Action>,
    /// The law of the country pack that asks for the minimum.
    pub law: Option<String>,
    /// The legal minimum of the country pack in days; 0 where no law asks for keeping.
    pub minimum_days: u32,
}

/// One item of a holder whose period may have ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Its ID in the holding module, without personal data.
    pub id: String,
    /// The parties (`pty_`) and cases (`cas_`) it belongs to, against which holds are checked.
    pub subjects: Vec<String>,
    /// When its period began.
    pub started_at: Instant,
}

/// The modules that hold data.
pub trait Holders: Send + Sync {
    /// The modules that hold items of this category.
    fn modules(&self, category: &str) -> Vec<String>;
    /// The items of a module whose period began before `before`, in the order of their IDs and
    /// after `after`; nothing if the module cannot say.
    fn due<'a>(
        &'a self,
        module: &'a str,
        category: &'a str,
        before: Instant,
        after: Option<&'a str>,
        limit: u32,
    ) -> Answer<'a, Option<Vec<Item>>>;
    /// Deletes what a module holds of a party, but for the categories in `keep`; true only when
    /// it is done, also when it was before.
    fn delete_party<'a>(
        &'a self,
        module: &'a str,
        party: PartyId,
        keep: &'a [String],
    ) -> Answer<'a, bool>;
    /// `party.Erase`: destroys the key of the party; true only when it is gone (CNS-053).
    fn erase_party(&self, party: PartyId) -> Answer<'_, bool>;
    /// Deletes the images and messages of the party; true only when they are gone.
    fn delete_media(&self, party: PartyId) -> Answer<'_, bool>;
    /// Carries out the action on one item; true only when it is done, also when it was before.
    fn act<'a>(
        &'a self,
        module: &'a str,
        category: &'a str,
        action: Action,
        item: &'a str,
    ) -> Answer<'a, bool>;
}
