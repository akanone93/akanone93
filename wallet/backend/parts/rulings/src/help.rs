// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The help articles (SUP-001): one document of the kind `help` for each, with a text in every
//! language of the institution.

use configuration::checks::Documents;
use kit_contract::{Caller, Code, Language, Token};
use kit_program::run::StartFault;
use serde_json::Value;
use support::Article;

use crate::{count, documents, each, flag, languages, word};

const KIND: &str = "help";

/// Who may be meant to read an article.
fn reader(value: &Value) -> Option<Caller> {
    let word = value.as_str()?;
    let all = [
        Caller::Customer,
        Caller::Agent,
        Caller::Merchant,
        Caller::Business,
    ];
    all.into_iter().find(|one| one.word() == word)
}

/// The article in one language; nothing if its title or text is missing there.
fn article(name: &str, value: &Value, language: &str) -> Option<Article> {
    let text = |part| word(value.get(part)?, language).filter(|text| !text.trim().is_empty());
    let audio = value.get("audio").and_then(|all| all.get(language));
    Some(Article {
        code: Code::parse(name).ok()?,
        version: count(value, "version").filter(|version| *version > 0)?,
        language: Language::parse(language).ok()?,
        title: text("title")?,
        body: text("body")?,
        audio: match audio {
            None => None,
            Some(audio) => Some(Token::parse(audio.as_str()?).ok()?),
        },
        links: each(value, "links", |link| Code::parse(link.as_str()?).ok())?,
        public: flag(value, "public")?,
        audience: each(value, "audience", reader)?,
        offline_rank: match value.get("offlineRank") {
            None => None,
            Some(_) => Some(count(value, "offlineRank")?),
        },
    })
}

/// Every article in every language of the institution.
///
/// # Errors
///
/// [`StartFault::Serve`] with the kind if an article cannot be used or lacks a language.
pub fn help(all: &Documents) -> Result<Vec<Article>, StartFault> {
    let languages = languages(all);
    let mut found = Vec::new();
    for (name, document) in documents(all, KIND) {
        // Without a language nobody could read the article, and nobody would notice.
        if languages.is_empty() {
            return Err(StartFault::Serve(KIND));
        }
        for language in &languages {
            found.push(article(name, document, language).ok_or(StartFault::Serve(KIND))?);
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use serde_json::json;

    use super::*;

    fn with(document: &Value) -> Result<Vec<Article>, StartFault> {
        let own = json!({"languages": ["en", "am"]});
        let all = [
            ("institution", "default", own),
            (KIND, "limits", document.clone()),
        ];
        let all = all.map(|(kind, name, one)| ((kind.to_owned(), name.to_owned()), one));
        help(&all.into_iter().collect())
    }

    // Verifies: SUP-001 (U).
    #[test]
    fn an_article_without_one_language_stops_the_release() {
        let good = json!({"version": 2, "title": {"en": "Limits", "am": "Gedeb"},
            "body": {"en": "Limits depend on your level.", "am": "Gedeb."},
            "links": ["WLT-1261"], "audience": ["customer"], "public": true, "offlineRank": 1});
        let found = with(&good).unwrap();
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|one| one.version == 2 && one.public));
        let changes: [(&str, Value); 6] = [
            ("title", json!({"en": "Limits"})),
            ("body", json!({"en": "Limits", "am": " "})),
            ("audience", json!(["staff"])),
            ("audio", json!({"am": 7})),
            ("version", json!(0)),
            ("offlineRank", json!(-1)),
        ];
        for (field, value) in changes {
            let mut bad = good.clone();
            bad[field] = value;
            assert!(with(&bad).is_err(), "{field}");
        }
        assert!(help(&Documents::default()).unwrap().is_empty());
    }
}
