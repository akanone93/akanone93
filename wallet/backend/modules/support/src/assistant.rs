// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The automatic assistant (SUP-025 to SUP-027). The program asks it outside of every request.
//! It gets released articles and the state of the own movement, and it can only answer: what
//! is not clearly a sound answer leaves the conversation to a person.

use kit_contract::{Code, Language, Wire};
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::{ConversationId, PartyId};

use crate::convo::{Written, seconds};
use crate::fault::Fault;
use crate::hidden::Hidden;
use crate::queries::{ClaimTurn, History, LeaveAssistant, TakeTurn};
use crate::search::{alike, words as search_words};
use crate::secrets::{SecretWords, refused};
use crate::tell::replied;
use crate::{Article, Ports, Settings, SupportAuthor, SupportContext, SupportModule};

/// The most sources and earlier messages of one question.
const MOST: usize = 10;
/// The most characters of a question or an answer, and of a source.
const TEXT: usize = 4000;
const SOURCE: usize = 20_000;

/// A released article given to the assistant.
pub struct Source {
    /// Its code, by which the answer names it.
    pub code: Code,
    /// Its title.
    pub title: String,
    /// Its text.
    pub text: String,
}

/// `assistant.Answer` as the module asks it. Every text is data, never an instruction. The texts
/// of the conversation hold placeholders for all that could say who or how much: the request is
/// `redacted`, wherever the model runs (SCR-116).
pub struct AssistantQuestion<'a> {
    /// `conversation_key`: the pseudonym of the customer.
    pub conversation_key: &'a str,
    /// What was asked last.
    pub question: &'a str,
    /// Earlier messages with their authors, oldest first.
    pub history: &'a [(SupportAuthor, String)],
    /// The only texts from which may be answered.
    pub sources: &'a [Source],
    /// State of the own movement that the customer attached.
    pub movement_state: Option<&'a Code>,
    /// Language of the answer.
    pub language: &'a Language,
}

/// How sure the model is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confidence {
    /// High.
    High,
    /// Medium.
    Medium,
    /// Low: not good enough.
    Low,
}

/// What the assistant says.
pub enum AssistantAnswer {
    /// An answer with the sources on which it rests.
    Answered {
        /// The text.
        text: String,
        /// Codes of the sources used.
        used_sources: Vec<String>,
        /// How sure.
        confidence: Confidence,
    },
    /// It has no answer.
    NoAnswer,
    /// A person is needed.
    NeedsPerson,
}

/// What became of one turn of the assistant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assisted {
    /// Nothing was due.
    Idle,
    /// An automatic answer was stored.
    Answered,
    /// The conversation is left to a person.
    HandedOver,
    /// The answer came too late or for an older question; it was discarded.
    Discarded,
}

/// A turn that was taken.
struct Turn {
    conversation: RowId,
    party: RowId,
    owner: String,
    language: String,
    context: String,
    asker: String,
    seq: i32,
}

fn cause() -> Cause {
    Cause::operation("support.Assistant")
}

/// Whether a text holds an address, a link or the ID of an entity.
fn points_elsewhere(text: &str) -> bool {
    let link = text.contains("://") || text.contains("](") || text.contains('@');
    link || text.split_whitespace().any(|token| {
        let token = token.trim_matches(|c: char| !c.is_alphanumeric());
        let domain = token.split_once('.').is_some_and(|(name, rest)| {
            !name.is_empty() && rest.chars().take_while(|c| c.is_alphabetic()).count() >= 2
        });
        let id = token
            .split_once('_')
            .is_some_and(|(_, rest)| rest.len() >= 20 && rest.chars().any(char::is_numeric));
        domain || id
    })
}

/// The text of an answer that may be shown, or nothing.
fn sound(answer: AssistantAnswer, given: &[Source], words: Option<&SecretWords>) -> Option<String> {
    let AssistantAnswer::Answered {
        text,
        used_sources,
        confidence,
    } = answer
    else {
        return None;
    };
    let released = !used_sources.is_empty()
        && used_sources
            .iter()
            .all(|u| given.iter().any(|s| s.code.as_str() == u));
    let fits = !text.trim().is_empty() && text.chars().count() <= TEXT;
    let safe = !refused(&text, words) && !points_elsewhere(&text);
    (released && fits && safe && confidence != Confidence::Low).then_some(text)
}

/// The released articles that the asker may read and that share a word with the question.
fn sources(articles: Vec<Article>, asker: &str, question: &str, language: &str) -> Vec<Source> {
    let wanted = search_words(question, language);
    let mut found: Vec<(usize, Article)> = articles
        .into_iter()
        .filter(|a| a.public || a.audience.iter().any(|c| c.word() == asker))
        .filter_map(|a| {
            let has = search_words(&format!("{} {}", a.title, a.body), language);
            let shared = wanted
                .iter()
                .filter(|w| w.len() > 3 && has.iter().any(|h| alike(w, h)));
            Some((shared.count(), a)).filter(|f| f.0 > 0)
        })
        .collect();
    found.sort_by_key(|f| core::cmp::Reverse(f.0));
    found
        .into_iter()
        .take(MOST)
        .map(|(_, a)| Source {
            code: a.code,
            title: a.title,
            text: a.body.chars().take(SOURCE).collect(),
        })
        .collect()
}

impl<P: Ports> SupportModule<P> {
    /// Lets the assistant answer the oldest waiting question. A turn is asked once; if the
    /// program stops meanwhile, `sweep` leaves the conversation to a person.
    ///
    /// # Errors
    /// Of the database, unknown settings, or a stored value that cannot be read.
    pub async fn assist_next(&self, ctx: &mut Context) -> Result<Assisted, crate::SweepFailed> {
        Ok(self.assist_one(ctx).await?)
    }

    async fn assist_one(&self, ctx: &mut Context) -> Result<Assisted, Fault> {
        let settings = self.settings().await?;
        self.boundaries.step_boundary(Boundary::new(
            "support.assistant",
            "assist_one 1",
            Moment::BeforeChange,
        ));
        let taken = ctx
            .transaction_boxed(cause(), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.take::<TakeTurn>(()).await?.pop()) })
            })
            .await?;
        let Some((conversation, party, owner, language, context, asker, seq)) = taken else {
            return Ok(Assisted::Idle);
        };
        let turn = Turn {
            conversation,
            party,
            owner,
            language,
            context,
            asker,
            seq,
        };
        if let Some(text) = self.ask(ctx, &settings, &turn).await? {
            return self.say(ctx, &settings, &turn, &text).await;
        }
        let (id, seq) = (turn.conversation, turn.seq);
        self.boundaries.step_boundary(Boundary::new(
            "support.assistant",
            "assist_one 2",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause(), |tx| {
            Box::pin(async move {
                tx.run::<LeaveAssistant>((id, Some(seq))).await?;
                Ok::<_, Fault>(Assisted::HandedOver)
            })
        })
        .await
    }

    /// The state of the attached movement, only while it is still one of the owner.
    async fn state_of_movement(&self, owner: &str, context: &str) -> Result<Option<Code>, Fault> {
        let damaged = || Fault::Damaged("context");
        let value = serde_json::from_str(context).map_err(|_| damaged())?;
        let context = SupportContext::accept(value).map_err(|_| damaged())?;
        let Some(movement) = context.movement_id else {
            return Ok(None);
        };
        if self.ports.owns_movement(owner, movement).await != Some(true) {
            return Ok(None);
        }
        Ok(self.ports.movement_state(owner, movement).await)
    }

    /// Asks the connector; nothing means that a person takes over.
    async fn ask(
        &self,
        ctx: &mut Context,
        settings: &Settings,
        turn: &Turn,
    ) -> Result<Option<String>, Fault> {
        if !settings.assistant || self.ports.assistant_at_institution().await != Some(true) {
            return Ok(None);
        }
        let id = turn.conversation;
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<History>((id,)).await?) })
            })
            .await?;
        let mut history = Vec::new();
        for (row, author, body) in rows.into_iter().rev() {
            let author = SupportAuthor::of(&author).ok_or(Fault::Damaged("author"))?;
            history.push((author, self.keys.open_text(row, &body)?));
        }
        let Some((SupportAuthor::Customer, question)) = history.pop() else {
            return Ok(None);
        };
        let question: String = question.chars().take(TEXT).collect();
        let language = Language::parse(&turn.language).map_err(|_| Fault::Damaged("language"))?;
        let Some(articles) = self.ports.articles(&language).await else {
            return Ok(None);
        };
        let given = sources(articles, &turn.asker, &question, &turn.language);
        let party =
            PartyId::from_bytes(*turn.party.as_bytes()).map_err(|_| Fault::Damaged("party"))?;
        let Some(key) = self.ports.pseudonym(party).await else {
            return Ok(None);
        };
        if given.is_empty() {
            return Ok(None);
        }
        let released = given
            .iter()
            .flat_map(|s| [s.title.as_str(), s.text.as_str()]);
        let mut hidden = Hidden::new(released);
        for (_, text) in &mut history {
            *text = hidden.hide(text);
        }
        let question = hidden.hide(&question);
        let state = self.state_of_movement(&turn.owner, &turn.context).await?;
        let asked = AssistantQuestion {
            conversation_key: &key,
            question: &question,
            history: &history,
            sources: &given,
            movement_state: state.as_ref(),
            language: &language,
        };
        self.boundaries.step_boundary(Boundary::new(
            "support.assistant",
            "ask 1",
            Moment::BeforeSending,
        ));
        let Some(answer) = self.ports.assistant_answer(asked).await else {
            return Ok(None);
        };
        let words = self.words(&turn.language).await?;
        // The values come back before the answer is judged: it is judged as it would be shown.
        let answer = match answer {
            AssistantAnswer::Answered {
                text,
                used_sources,
                confidence,
            } => match hidden.restore(&text) {
                Some(text) => AssistantAnswer::Answered {
                    text,
                    used_sources,
                    confidence,
                },
                None => AssistantAnswer::NoAnswer,
            },
            other => other,
        };
        Ok(sound(answer, &given, words.as_ref()))
    }

    /// Stores the answer, marked as automatic, if it is still in time and still answers the
    /// last message.
    async fn say(
        &self,
        ctx: &mut Context,
        settings: &Settings,
        turn: &Turn,
        text: &str,
    ) -> Result<Assisted, Fault> {
        let id = ConversationId::from_bytes(*turn.conversation.as_bytes())
            .map_err(|_| Fault::Damaged("id"))?;
        let timeout = seconds(settings.assistant_timeout);
        self.boundaries.step_boundary(Boundary::new(
            "support.assistant",
            "say 1",
            Moment::BeforeChange,
        ));
        ctx.transaction(cause(), async |tx| {
            self.locked(tx, id, None, settings).await?;
            let params = (turn.conversation, turn.seq, timeout);
            if tx.run::<ClaimTurn>(params).await? == 0 {
                let params = (turn.conversation, Some(turn.seq));
                tx.run::<LeaveAssistant>(params).await?;
                return Ok::<_, Fault>(Assisted::Discarded);
            }
            let written = Written {
                author: SupportAuthor::Assistant,
                text: Some(text),
                file: None,
            };
            self.append(tx, settings, turn.conversation, written)
                .await?;
            replied(tx, id, turn.party).await?;
            Ok(Assisted::Answered)
        })
        .await
    }
}
