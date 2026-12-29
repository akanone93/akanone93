// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Help articles (SUP-001 to SUP-006): released documents of the configuration, found with
//! mistakes, read by whom they are meant for, and rated.

use kit_contract::{Admitted, Language, PersonalNote, PersonalText, Principal};
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::PartyId;

use crate::fault::Fault;
use crate::once::Once;
use crate::queries::{NoteMiss, RateArticle};
use crate::seal::reveal;
use crate::search::{alike, scrubbed, words};
use crate::{
    Article, GetArticleRequest, GetArticleResponse, Ports, RateArticleRequest, RateArticleResponse,
    SearchHelpRequest, SearchHelpResponse, SupportArticle, SupportModule, op,
};

/// Articles of one answer.
const MOST: usize = 50;

/// Whether the caller may read the article. An operation that is open to the public learns
/// nothing of who asks, so only public articles leave it; a signed-in person is known where an
/// article is rated.
fn readable(article: &Article, principal: &Principal) -> bool {
    let meant = article.audience.is_empty() || article.audience.contains(&principal.caller());
    article.public || principal.party().is_some() && meant
}

fn shown(article: &Article, body: bool) -> Result<SupportArticle, Fault> {
    let damaged = |_| Fault::Damaged("article");
    let body = body.then(|| PersonalNote::parse(article.body.clone()));
    Ok(SupportArticle {
        code: article.code.clone(),
        version: article.version,
        language: article.language.clone(),
        title: PersonalText::new(article.title.clone()),
        body: body.transpose().map_err(damaged)?,
        audio: article.audio.clone(),
        links: article.links.clone(),
        offline_rank: article.offline_rank,
    })
}

/// How well the article fits: words found in the title count first; nothing if one word of
/// the search stands nowhere.
fn score(article: &Article, wanted: &[Vec<char>], language: &str) -> Option<usize> {
    let title = words(&article.title, language);
    let mut rest = words(&article.body, language);
    rest.extend(words(article.code.as_str(), language));
    let mut in_title = 0_usize;
    for word in wanted {
        if title.iter().any(|found| alike(word, found)) {
            in_title = in_title.saturating_add(1);
        } else if !rest.iter().any(|found| alike(word, found)) {
            return None;
        }
    }
    Some(in_title)
}

impl<P: Ports> SupportModule<P> {
    async fn readable_articles(
        &self,
        language: &Language,
        principal: &Principal,
    ) -> Result<Vec<Article>, Fault> {
        let all = self.ports.articles(language).await;
        let mut all = all.ok_or_else(Fault::unanswered)?;
        all.retain(|a| a.language == *language && readable(a, principal));
        Ok(all)
    }

    pub(crate) async fn search_help_now(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SearchHelp>,
        request: SearchHelpRequest,
    ) -> Result<SearchHelpResponse, Fault> {
        let language = &request.language;
        let mut all = self
            .readable_articles(language, admitted.principal())
            .await?;
        let query = request.query.as_ref().map_or("", reveal);
        let wanted = words(query, language.as_str());
        // The articles that link the shown error stand for the search (SUP-002).
        let linked: Vec<Article> = request.error_code.as_ref().map_or_else(Vec::new, |code| {
            let links = all.iter().filter(|a| a.links.contains(code));
            links.take(MOST).cloned().collect()
        });
        let found: Vec<Article> = if !linked.is_empty() {
            linked
        } else if wanted.is_empty() {
            // The articles that the device keeps.
            let settings = self.settings().await?;
            let most = usize::try_from(settings.offline_articles).unwrap_or(MOST);
            all.retain(|a| a.offline_rank.is_some());
            all.sort_by_key(|a| (a.offline_rank, a.code.clone()));
            all.truncate(most.min(MOST));
            all
        } else {
            let mut ranked: Vec<(usize, Article)> = all
                .into_iter()
                .filter_map(|a| score(&a, &wanted, language.as_str()).map(|s| (s, a)))
                .collect();
            ranked.sort_by_key(|(s, a)| {
                (
                    core::cmp::Reverse(*s),
                    a.offline_rank.unwrap_or(u32::MAX),
                    a.code.clone(),
                )
            });
            ranked.into_iter().take(MOST).map(|(_, a)| a).collect()
        };
        if found.is_empty()
            && !wanted.is_empty()
            && let Some(kept) = scrubbed(query)
        {
            note_miss(&self.boundaries, ctx, language, &kept).await?;
        }
        let articles = found.iter().map(|a| shown(a, false));
        let notices = ctx
            .read_boxed(|rx| {
                let (this, language) = (self, language.clone());
                Box::pin(async move { this.notices_read(rx, &language).await })
            })
            .await?;
        Ok(SearchHelpResponse {
            articles: articles.collect::<Result<_, _>>()?,
            notices,
        })
    }

    pub(crate) async fn get_article_now(
        &self,
        admitted: &Admitted<op::GetArticle>,
        request: GetArticleRequest,
    ) -> Result<GetArticleResponse, Fault> {
        let all = self
            .readable_articles(&request.language, admitted.principal())
            .await?;
        let article = all.iter().find(|a| a.code == request.code);
        let article = article.ok_or_else(Fault::not_found)?;
        Ok(GetArticleResponse {
            article: shown(article, true)?,
        })
    }

    pub(crate) async fn rate_article_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RateArticle>,
        request: RateArticleRequest,
    ) -> Result<RateArticleResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let party: PartyId = admitted.principal().party().ok_or_else(Fault::not_found)?;
        let all = self
            .readable_articles(&request.language, admitted.principal())
            .await?;
        let known = all
            .iter()
            .any(|a| a.code == request.code && a.version == request.version);
        if !known {
            return Err(Fault::not_found());
        }
        let version = i32::try_from(request.version).map_err(|_| Fault::invalid("version"))?;
        let params = (
            request.code.as_str(),
            version,
            RowId::new(party.to_bytes()),
            request.language.as_str(),
            request.helped,
        );
        tx.run::<RateArticle>(params).await?;
        let answer = RateArticleResponse {};
        once.keep(&self.keys, tx, &answer).await?;
        Ok(answer)
    }
}

async fn note_miss(
    boundaries: &Boundaries,
    ctx: &mut Context,
    language: &Language,
    query: &str,
) -> Result<(), Fault> {
    let (language, query) = (language.as_str().to_owned(), query.to_owned());
    boundaries.step_boundary(Boundary::new(
        "support.SearchHelp",
        "note_miss 1",
        Moment::BeforeChange,
    ));
    ctx.transaction_boxed(Cause::operation("support.SearchHelp"), |tx| {
        let (language, query) = (language.clone(), query.clone());
        Box::pin(async move {
            tx.run::<NoteMiss>((&language, &query)).await?;
            Ok::<_, Fault>(())
        })
    })
    .await
}
