// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What editors of help see (`SUP-004`, `SUP-006`), the check of the articles before a release
//! (`SUP-001`) and the one question of satisfaction (`SUP-083`).

use kit_contract::{Code, Language, Principal, Refusal};
use kit_db::{Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ComplaintId, ConversationId, DisputeId};

use crate::SupportError;
use crate::complaint::mine;
use crate::fault::Fault;
use crate::module::SupportModule;
use crate::ports::{Article, Ports};
use crate::queries::{AnswerSatisfaction, ArticleShares, AskSatisfaction, SearchMisses};

/// The permission of who edits articles.
const CONTENT: &str = "wallet.support.content";

/// What was searched and not found, and how often readers were helped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpReport {
    /// Language, the text without digits and addresses, and how often; the most often first.
    pub misses: Vec<(String, String, u64)>,
    /// Article, version, how many were helped and how many answered.
    pub shares: Vec<(String, u32, u64, u64)>,
}

/// What a question of satisfaction is about.
#[derive(Debug, Clone, Copy)]
pub enum Closed {
    /// A conversation.
    Conversation(ConversationId),
    /// A complaint.
    Complaint(ComplaintId),
    /// A dispute.
    Dispute(DisputeId),
}

impl Closed {
    fn row(self) -> RowId {
        RowId::new(match self {
            Self::Conversation(id) => id.to_bytes(),
            Self::Complaint(id) => id.to_bytes(),
            Self::Dispute(id) => id.to_bytes(),
        })
    }
}

/// The articles that lack a text in a language of the institution; a release with one of
/// these fails the check of configuration.
#[must_use]
pub fn check_articles(languages: &[Language], articles: &[Article]) -> Vec<(Code, Language)> {
    let mut missing: Vec<(Code, Language)> = Vec::new();
    for article in articles {
        for language in languages {
            let written = articles.iter().any(|a| {
                a.code == article.code
                    && &a.language == language
                    && !a.title.trim().is_empty()
                    && !a.body.trim().is_empty()
            });
            let gap = (article.code.clone(), language.clone());
            if !written && !missing.contains(&gap) {
                missing.push(gap);
            }
        }
    }
    missing
}

fn count(n: i64) -> Result<u64, Fault> {
    u64::try_from(n).map_err(|_| Fault::Damaged("count"))
}

impl<P: Ports> SupportModule<P> {
    /// The searches without a result by count, and the share of readers that each version of
    /// an article helped.
    ///
    /// # Errors
    /// `NotAllowed` without the permission of editors, and without the database.
    pub async fn help_report(
        &self,
        ctx: &mut Context,
        principal: &Principal,
    ) -> Result<HelpReport, Refusal<SupportError>> {
        let signed = principal.evidence().signed();
        if !signed.is_some_and(|s| s.holds(CONTENT)) {
            return Err(Fault::General(GeneralError::NotAllowed).into());
        }
        let (misses, shares) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let misses = rx.all::<SearchMisses>(()).await?;
                    let shares = rx.all::<ArticleShares>(()).await?;
                    Ok::<_, Fault>((misses, shares))
                })
            })
            .await?;
        let misses = misses
            .into_iter()
            .map(|(language, query, n)| Ok((language, query, count(n)?)));
        let shares = shares.into_iter().map(|(article, version, helped, all)| {
            let version = u32::try_from(version).map_err(|_| Fault::Damaged("version"))?;
            Ok((article, version, count(helped)?, count(all)?))
        });
        Ok(HelpReport {
            misses: misses.collect::<Result<_, Fault>>()?,
            shares: shares.collect::<Result<_, Fault>>()?,
        })
    }

    /// Whether the question of satisfaction is to be shown now: once for the own closed
    /// case, never again.
    ///
    /// # Errors
    /// `NotFound` for a caller that is no signed-in person, and without the database.
    pub async fn ask_satisfaction(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        about: Closed,
    ) -> Result<bool, Refusal<SupportError>> {
        let (owner, _) = mine(principal)?;
        let (subject, owner) = (about.row(), &*owner);
        self.boundaries.step_boundary(Boundary::new(
            "support.AskSatisfaction",
            "ask_satisfaction 1",
            Moment::BeforeChange,
        ));
        let asked = ctx
            .transaction_boxed(Cause::operation("support.AskSatisfaction"), |tx| {
                Box::pin(async move {
                    let n = tx.run::<AskSatisfaction>((subject, owner)).await?;
                    Ok::<_, Fault>(n)
                })
            })
            .await?;
        Ok(asked == 1)
    }

    /// The answer, from 1 to 5, taken once. It changes nothing of the case.
    ///
    /// # Errors
    /// `NotFound` where no question of the caller waits for an answer.
    pub async fn answer_satisfaction(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        about: Closed,
        score: u8,
    ) -> Result<(), Refusal<SupportError>> {
        let (owner, _) = mine(principal)?;
        if !(1..=5).contains(&score) {
            return Err(Fault::invalid("score").into());
        }
        let (subject, owner, score) = (about.row(), &*owner, i32::from(score));
        self.boundaries.step_boundary(Boundary::new(
            "support.AnswerSatisfaction",
            "answer_satisfaction 1",
            Moment::BeforeChange,
        ));
        let taken = ctx
            .transaction_boxed(Cause::operation("support.AnswerSatisfaction"), |tx| {
                Box::pin(async move {
                    let params = (subject, owner, score);
                    let n = tx.run::<AnswerSatisfaction>(params).await?;
                    Ok::<_, Fault>(n)
                })
            })
            .await?;
        if taken != 1 {
            return Err(Fault::not_found().into());
        }
        Ok(())
    }
}
