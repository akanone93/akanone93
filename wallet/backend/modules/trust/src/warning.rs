// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Warnings before a payment (`TRS-040`, `TRS-042`, `TRS-043`, `TRS-045`): the codes for one
//! quote, one final answer for each, handed to `risk` with the proof of the request.

use core::time::Duration;
use kit_flow::{Boundary, Moment};

use kit_contract::{Admitted, Channel, Language, Principal, Token};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_ids::{BusinessDate, MovementId, PartyId, QuoteId, SessionId};
use tokio::time::timeout;

use crate::fault::Fault;
use crate::module::{TrustModule, row};
use crate::once::Once;
use crate::ports::{Ports, QuoteFacts, WarningRecord};
use crate::queries::{
    AnswerRow, AnswersOf, LeaveWarning, NoteTold, RecordedAnswer, ReportedMovements, ResendAnswer,
    ShowWarnings, WarnedToday, WarningEffects, WarningRow,
};
use crate::stop::{channel, hold};
use crate::sweep::SweepFailed;
use crate::tell::tell;
use crate::view::coded;
use crate::{
    AnswerWarningRequest, AnswerWarningResponse, GetWarningReportRequest, GetWarningReportResponse,
    GetWarningRequest, GetWarningResponse, TrustError, TrustEvent, TrustWarningAnswer,
    TrustWarningAnswered, TrustWarningCode, TrustWarningEffect, TrustWarningShown, op,
};

const ANSWER: &str = "trust.AnswerWarning";

/// The bounds of `trust.warningPause`; where it is not known the longest holds.
const PAUSE: (u64, u64) = (3, 60);

/// The lowest `trust.warningShare`, used where it is not known.
const LEAST_SHARE: u32 = 50;

/// More reported payments than this in one range are not counted: the range is too wide.
const REPORTED_MOST: usize = 5000;

fn code_of(word: &str) -> Result<TrustWarningCode, Fault> {
    coded(TrustWarningCode::ALL, TrustWarningCode::code, word)
}

/// How an answer is proven: the pass of the phone, or the USSD session.
#[derive(Clone)]
struct Proof {
    pass: Option<Token>,
    session: Option<SessionId>,
}

/// An answer that is to be saved and handed on.
struct Asked<'a> {
    party: PartyId,
    quote: QuoteId,
    request: &'a AnswerWarningRequest,
    proof: Option<(Proof, Vec<u8>)>,
    channel: &'static str,
}

fn shown(asked: &Asked<'_>, answer: Option<TrustWarningAnswer>) -> TrustEvent {
    TrustEvent::WarningShown(TrustWarningShown {
        quote_id: asked.quote,
        party_id: asked.party,
        warning: asked.request.warning,
        answer,
    })
}

/// Saves the answer, or that the person left without one.
async fn save(tx: &mut Tx<'_>, asked: &Asked<'_>) -> Result<(), Fault> {
    let party = row(asked.party.to_bytes());
    hold(tx, party).await?;
    let (quote, warning) = (row(asked.quote.to_bytes()), asked.request.warning.code());
    let found = tx.optional::<WarningRow>((quote, warning)).await?;
    let Some((whose, answered, recorded, left, waited, open)) = found else {
        return Err(TrustError::WarningNotAnswered.into());
    };
    if whose != party {
        return Err(TrustError::WarningNotForQuote.into());
    }
    let Some(answer) = asked.request.answer else {
        if !left && answered.is_none() {
            tx.run::<LeaveWarning>((quote, warning)).await?;
            tell(tx, asked.party, shown(asked, None)).await?;
        }
        return Ok(());
    };
    let (_, hash) = asked.proof.as_ref().ok_or_else(Fault::unanswered)?;
    match answered.as_deref() {
        Some(first) if first == answer.code() && !recorded && open => {
            tx.run::<ResendAnswer>((quote, warning, hash)).await?;
        }
        Some(_) => return Err(TrustError::WarningNotForQuote.into()),
        None if !open => return Err(TrustError::WarningNotForQuote.into()),
        None if answer == TrustWarningAnswer::GoesOn && !waited => {
            return Err(TrustError::WarningTooEarly.into());
        }
        None => {
            let params = (
                quote,
                warning,
                answer.code(),
                asked.request.language.as_str(),
                &*asked.request.text_version.to_string(),
                asked.channel,
                &hash[..],
            );
            if tx.run::<AnswerRow>(params).await? != 1 {
                return Err(TrustError::WarningNotForQuote.into());
            }
            tell(tx, asked.party, shown(asked, Some(answer))).await?;
        }
    }
    Ok(())
}

impl<P: Ports> TrustModule<P> {
    /// The quote of this party; anybody else's does not exist.
    async fn own_quote(&self, party: PartyId, quote: QuoteId) -> Result<QuoteFacts, Fault> {
        let found = self.ask(self.ports.quote(quote)).await;
        let found = found.ok_or_else(Fault::unanswered)?;
        found
            .filter(|facts| facts.party == party)
            .ok_or_else(Fault::not_found)
    }

    /// The languages in which every text of the institution stands.
    pub(crate) async fn active_languages(&self) -> Result<Vec<Language>, Fault> {
        let found = self.ask(self.ports.languages()).await;
        found
            .filter(|all| !all.is_empty())
            .ok_or_else(Fault::unanswered)
    }

    pub(crate) async fn warnings_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetWarning>,
        request: GetWarningRequest,
    ) -> Result<GetWarningResponse, Fault> {
        let (party, _) = self.whose(admitted.principal(), None).await?;
        let facts = self.own_quote(party, request.quote_id).await?;
        // A warning that the module does not know cannot be shown, and is not left out.
        let mut warnings = Vec::new();
        for word in &facts.warnings {
            let code = code_of(word).map_err(|_| Fault::unanswered())?;
            if !warnings.contains(&code) {
                warnings.push(code);
            }
        }
        let mut pauses = Vec::new();
        for code in &warnings {
            let pause = self.ask(self.ports.warning_pause(*code)).await;
            let pause = pause.map_or(PAUSE.1, |p| p.as_secs().clamp(PAUSE.0, PAUSE.1));
            pauses.push(i64::try_from(pause).map_err(|_| Fault::Damaged("pause"))?);
        }
        let words: Vec<String> = warnings.iter().map(|w| w.code().to_owned()).collect();
        let (quote, id) = (row(request.quote_id.to_bytes()), row(party.to_bytes()));
        let until = At(facts.until);
        if !warnings.is_empty() {
            let (words, pauses) = (words.clone(), &pauses);
            let words = &words;
            self.boundaries.step_boundary(Boundary::new(
                "trust.warning",
                "warnings_of 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("trust.GetWarning"), |tx| {
                Box::pin(async move {
                    let params = (quote, id, until, &words[..], &pauses[..]);
                    tx.run::<ShowWarnings>(params).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        let notices = self.notices_for(ctx, words).await?;
        Ok(GetWarningResponse { warnings, notices })
    }

    async fn proof(&self, principal: &Principal) -> Result<(Proof, Vec<u8>), Fault> {
        let proof = if principal.channel() == Channel::Ussd {
            let session = principal
                .evidence()
                .session()
                .ok_or_else(Fault::unanswered)?;
            Proof {
                pass: None,
                session: Some(session.id()),
            }
        } else {
            let pass = self.ask(self.ports.pass_of(principal)).await;
            Proof {
                pass: Some(pass.ok_or_else(Fault::unanswered)?),
                session: None,
            }
        };
        let session = proof.session.map(|s| s.to_string());
        let text = proof
            .pass
            .as_ref()
            .map_or(session.as_deref().unwrap_or_default(), Token::as_str);
        let hash = self.keys.mac("pass", &[text.as_bytes()]);
        Ok((proof, hash))
    }

    /// Saves the answer and hands it to `risk`: false when nobody knows whether it has it.
    async fn hand_on(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerWarning>,
        request: &AnswerWarningRequest,
        party: PartyId,
        once: &Once,
    ) -> Result<bool, Fault> {
        let facts = self.own_quote(party, request.quote_id).await?;
        if !facts.warnings.iter().any(|w| w == request.warning.code()) {
            return Err(TrustError::WarningNotForQuote.into());
        }
        if !self.active_languages().await?.contains(&request.language) {
            return Err(Fault::invalid("language"));
        }
        let principal = admitted.principal();
        let proof = match request.answer {
            Some(_) => Some(self.proof(principal).await?),
            None => None,
        };
        let asked = Asked {
            party,
            quote: request.quote_id,
            request,
            proof,
            channel: channel(principal),
        };
        let asked = &asked;
        self.boundaries.step_boundary(Boundary::new(
            "trust.warning",
            "hand_on 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(ANSWER), |tx| {
            Box::pin(async move { save(tx, asked).await })
        })
        .await?;
        let taken = match (request.answer, &asked.proof) {
            (Some(answer), Some((proof, _))) => {
                let record = WarningRecord {
                    party,
                    quote: request.quote_id,
                    warning: request.warning,
                    answer,
                    pass: proof.pass.clone(),
                    session: proof.session,
                };
                self.boundaries.step_boundary(Boundary::new(
                    "trust.warning",
                    "hand_on 2",
                    Moment::BeforeSending,
                ));
                let taken = timeout(self.timing.step, self.ports.record_answer(&record)).await;
                match taken.ok().flatten() {
                    Some(true) => true,
                    Some(false) => return Err(TrustError::WarningNotForQuote.into()),
                    None => return Ok(false),
                }
            }
            _ => false,
        };
        let (quote, warning) = (row(request.quote_id.to_bytes()), request.warning.code());
        self.boundaries.step_boundary(Boundary::new(
            "trust.warning",
            "hand_on 3",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(Cause::operation(ANSWER), |tx| {
            Box::pin(async move {
                if taken {
                    tx.run::<RecordedAnswer>((quote, warning)).await?;
                }
                once.keep(tx, &AnswerWarningResponse {}).await
            })
        })
        .await?;
        Ok(true)
    }

    /// The answer, and the quote where it is not known whether `risk` has it.
    pub(crate) async fn answer_to(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerWarning>,
        request: AnswerWarningRequest,
    ) -> Result<(AnswerWarningResponse, Option<QuoteId>), Fault> {
        let (party, _) = self.whose(admitted.principal(), None).await?;
        let (once, first) = self.keyed(ctx, admitted, &request, party).await?;
        if let Some(first) = first {
            return Ok((first, None));
        }
        let done = self.hand_on(ctx, admitted, &request, party, &once).await;
        let known = match done {
            Ok(true) => true,
            // Nothing is kept for the key, so that the same answer is handed on again.
            Ok(false) => {
                let refused = Err::<(), _>(Fault::unanswered());
                self.free_refused(ctx, &once, ANSWER, refused).await.ok();
                false
            }
            Err(refused) => {
                return self.free_refused(ctx, &once, ANSWER, Err(refused)).await;
            }
        };
        Ok((
            AnswerWarningResponse {},
            (!known).then_some(request.quote_id),
        ))
    }

    /// The answers of a party, for staff.
    pub(crate) async fn answers_of(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<Vec<TrustWarningAnswered>, Fault> {
        let id: RowId = row(party.to_bytes());
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let rows = rx.all::<AnswersOf>((id,)).await;
                    rows.map_err(Fault::from)
                })
            })
            .await?;
        rows.into_iter()
            .map(|(quote, warning, answer, shown_at)| {
                let answer = answer
                    .map(|word| coded(TrustWarningAnswer::ALL, TrustWarningAnswer::code, &word));
                Ok(TrustWarningAnswered {
                    quote_id: QuoteId::from_bytes(*quote.as_bytes())
                        .map_err(|_| Fault::Damaged("quote"))?,
                    warning: code_of(&warning)?,
                    answer: answer.transpose()?,
                    shown_at: shown_at.0,
                })
            })
            .collect()
    }

    pub(crate) async fn warning_report(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetWarningReport>,
        request: GetWarningReportRequest,
    ) -> Result<GetWarningReportResponse, Fault> {
        let from = request.from.map(|d| d.to_string());
        let until = request.until.map(|d| d.to_string());
        let range = (from, until);
        let reported = self.reported_quotes(ctx, range.0.as_deref()).await?;
        let (range, reported) = (&range, &reported[..]);
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let range = (range.0.as_deref(), range.1.as_deref(), reported);
                    let rows = rx.all::<WarningEffects>(range).await;
                    rows.map_err(Fault::from)
                })
            })
            .await?;
        let count = |n: i64| u64::try_from(n).map_err(|_| Fault::Damaged("count"));
        let rows = rows
            .into_iter()
            .map(|(warning, week, shown, stopped, told, goes_on, fraud)| {
                Ok(TrustWarningEffect {
                    week: BusinessDate::parse(&week).map_err(|_| Fault::Damaged("week"))?,
                    reported_as_fraud: count(fraud)?,
                    warning: code_of(&warning)?,
                    shown: count(shown)?,
                    stopped: count(stopped)?,
                    told_by_someone: count(told)?,
                    goes_on: count(goes_on)?,
                })
            })
            .collect::<Result<_, Fault>>()?;
        Ok(GetWarningReportResponse { rows })
    }

    /// `TRS-045`: staff are told once a day when warnings are seen too often to be read.
    /// The quotes of the payments that were reported as fraud since the start of the range.
    /// Trust keeps movements; whose quote each was, the program knows.
    async fn reported_quotes(
        &self,
        ctx: &mut Context,
        from: Option<&str>,
    ) -> Result<Vec<RowId>, Fault> {
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let rows = rx.all::<ReportedMovements>((from,)).await;
                    rows.map_err(Fault::from)
                })
            })
            .await?;
        if rows.len() > REPORTED_MOST {
            return Err(Fault::unanswered());
        }
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let movements: Result<Vec<_>, _> = rows
            .iter()
            .map(|(m,)| MovementId::from_bytes(*m.as_bytes()))
            .collect();
        let movements = movements.map_err(|_| Fault::Damaged("movement"))?;
        let quotes = self.ask(self.ports.quotes_of(&movements)).await;
        let quotes = quotes.ok_or_else(Fault::unanswered)?;
        Ok(quotes.iter().map(|q| row(q.to_bytes())).collect())
    }

    pub(crate) async fn watch_warnings(&self, ctx: &mut Context) -> Result<(), SweepFailed> {
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<WarnedToday>(()).await;
                    found.map_err(Fault::from)
                })
            })
            .await
            .map_err(|_| SweepFailed)?;
        let Some((warned, false)) = found else {
            return Ok(());
        };
        let warned = u64::try_from(warned).map_err(|_| SweepFailed)?;
        if warned == 0 {
            return Ok(());
        }
        let payments = self.ask(self.ports.payments_today()).await;
        let payments = payments.ok_or(SweepFailed)?;
        let share = self.ask(self.ports.warning_share()).await;
        let share = share.unwrap_or(LEAST_SHARE);
        if warned.saturating_mul(10_000) <= payments.saturating_mul(u64::from(share)) {
            return Ok(());
        }
        let limit: Duration = self.timing.question;
        self.boundaries.step_boundary(Boundary::new(
            "trust.warning",
            "watch_warnings 1",
            Moment::BeforeSending,
        ));
        let told = timeout(limit, self.ports.warnings_too_common(warned, payments)).await;
        if told.ok().flatten() != Some(true) {
            return Err(SweepFailed);
        }
        self.boundaries.step_boundary(Boundary::new(
            "trust.warning",
            "watch_warnings 2",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(Cause::operation("trust.WatchWarnings"), |tx| {
            Box::pin(async move { tx.run::<NoteTold>(()).await.map_err(Fault::from) })
        })
        .await
        .map_err(|_: Fault| SweepFailed)?;
        Ok(())
    }
}
