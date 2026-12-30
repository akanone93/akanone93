// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The languages of the institution (`reach.GetLanguages`), which of them is used where one is
//! not offered (`RCH-007`), and what is said once (`RCH-002`, `RCH-007`).

use std::sync::Arc;

use kit_contract::{Code, Language, Refusal};
use kit_db::{Cause, Context, DbError};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::fault::{Fault, refusal};
use crate::preferences::row_of;
use crate::queries::{NoteMissing, NoteNotice};
use crate::settings::{Configuration, LanguageEntry};
use crate::tell::tell;
use crate::{
    GetLanguagesResponse, ReachError, ReachEvent, ReachLanguage, ReachModule,
    ReachTranslationMissing,
};

/// The offered languages, if the settings make sense: at least one, no code twice, and every
/// parent offered. Anything else stops.
pub(crate) fn offered(
    configuration: &Arc<dyn Configuration>,
) -> Result<Vec<LanguageEntry>, Refusal<ReachError>> {
    let entries = configuration.languages().unwrap_or_default();
    let known = |code: &str| entries.iter().filter(|e| e.code == code).count();
    let sound = entries
        .iter()
        .all(|e| known(&e.code) == 1 && e.parent.as_ref().is_none_or(|parent| known(parent) == 1));
    if entries.is_empty() || !sound {
        return Err(GeneralError::StoppedForSafety.into());
    }
    Ok(entries)
}

fn shown(entry: LanguageEntry) -> Option<ReachLanguage> {
    let parent = match entry.parent {
        Some(parent) => Some(Language::parse(&parent).ok()?),
        None => None,
    };
    Some(ReachLanguage {
        code: Language::parse(&entry.code).ok()?,
        script: Code::parse(&entry.script).ok()?,
        direction: entry.direction,
        calendar: entry.calendar,
        parent,
        binding: entry.binding,
    })
}

pub(crate) fn answer(
    configuration: &Arc<dyn Configuration>,
) -> Result<GetLanguagesResponse, Refusal<ReachError>> {
    let languages = offered(configuration)?.into_iter().map(shown);
    let languages: Option<Vec<_>> = languages.collect();
    let languages = languages.ok_or(GeneralError::StoppedForSafety)?;
    Ok(GetLanguagesResponse { languages })
}

/// The entry of a language that is chosen.
///
/// # Errors
/// `LanguageNotOffered` for a language that the institution does not offer.
pub fn chosen<'a>(
    entries: &'a [LanguageEntry],
    code: &str,
) -> Result<&'a LanguageEntry, ReachError> {
    let found = entries.iter().find(|entry| entry.code == code);
    found.ok_or(ReachError::LanguageNotOffered)
}

/// The language to use for a stored choice, and whether it is another one, of which the
/// customer is told once. Nothing where the institution offers none.
#[must_use]
pub fn effective<'a>(
    entries: &'a [LanguageEntry],
    stored: &str,
) -> Option<(&'a LanguageEntry, bool)> {
    match chosen(entries, stored) {
        Ok(entry) => Some((entry, false)),
        Err(_) => entries.first().map(|first| (first, true)),
    }
}

/// Where a missing text of a language is looked for, in order: the language, its parents (by
/// the settings, else by dropping the region), then the first language of the institution.
#[must_use]
pub fn chain(entries: &[LanguageEntry], code: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut next = Some(code.to_owned());
    while let Some(code) = next.take().filter(|code| !found.contains(code)) {
        let entry = entries.iter().find(|entry| entry.code == code);
        next = entry
            .and_then(|entry| entry.parent.clone())
            .or_else(|| code.rsplit_once('-').map(|(base, _)| base.to_owned()));
        found.push(code);
    }
    if let Some(first) = entries.first().filter(|e| !found.contains(&e.code)) {
        found.push(first.code.clone());
    }
    found
}

impl ReachModule {
    /// Announces that a text was missing, once a day for each key. `true` where this call did.
    ///
    /// # Errors
    /// The database has not answered; nothing was announced.
    pub async fn translation_missing(
        &self,
        ctx: &mut Context,
        key: &Code,
        language: &Language,
    ) -> Result<bool, Refusal<ReachError>> {
        let cause = Cause::operation("reach.TranslationMissing");
        let boundary = Boundary::new("reach.TranslationMissing", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let noted = ctx
            .transaction_boxed(cause, |tx| {
                Box::pin(async move {
                    let params = (key.as_str(), language.as_str());
                    let Some((day,)) = tx.optional::<NoteMissing>(params).await? else {
                        return Ok::<_, DbError>(Ok(false));
                    };
                    let event = ReachEvent::TranslationMissing(ReachTranslationMissing {
                        text_key: key.clone(),
                        language: language.clone(),
                    });
                    Ok(tell(tx, &day, event).await.map(|()| true))
                })
            })
            .await;
        noted
            .map_err(Fault::Database)
            .and_then(|x| x)
            .map_err(refusal)
    }

    /// Whether the customer is still to be told that their language is not offered: `true`
    /// once for each person and language.
    ///
    /// # Errors
    /// The database has not answered.
    pub async fn tell_fallback(
        &self,
        ctx: &mut Context,
        party: PartyId,
        language: &Language,
    ) -> Result<bool, Refusal<ReachError>> {
        let row = row_of(party);
        let cause = Cause::operation("reach.LanguageFallback");
        let boundary = Boundary::new("reach.TellFallback", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let added = ctx
            .transaction_boxed(cause, |tx| {
                Box::pin(async move { tx.run::<NoteNotice>((row, language.as_str())).await })
            })
            .await;
        added
            .map(|rows| rows > 0)
            .map_err(|error| refusal(Fault::Database(error)))
    }
}
