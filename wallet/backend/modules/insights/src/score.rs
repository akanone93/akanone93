// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `insight.GetCreditScore` (`INS-050` to `INS-053`). A view is reserved in the database before
//! the bureau is asked, the bureau is asked once for one key, and only a report about the person
//! who asked is kept. An answer that does not come counts for nothing and shows nothing.

use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::{Admitted, Code, Declared, Wire};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::entries::day;
use crate::gate::{hold, require};
use crate::module::session_party;
use crate::queries::{
    ScoreAsk, ScoreFailed, ScoreForget, ScoreKey, ScoreLast, ScoreShown, ScoreUsed,
};
use crate::rules::hex;
use crate::{
    BureauReport, Fault, GetCreditScoreRequest, GetCreditScoreResponse, InsightError,
    InsightModule, op,
};

const FLOW: &str = "insight.GetCreditScore";
/// The factors that a view names (`INS-051`, `INS-062`); the database keeps the same list. A
/// report with another factor is not shown.
pub const FACTOR_CODES: [&str; 5] = [
    "history",
    "payment_record",
    "amounts_owed",
    "new_requests",
    "kinds_of_credit",
];

/// The highest scale that a report may name.
const HIGHEST_SCALE: u32 = 100_000;

/// One attempt under a key.
#[derive(Clone)]
struct Attempt {
    party: PartyId,
    number: i64,
    caller: String,
    key: String,
    content: String,
    month: String,
    now: String,
    allowed: i32,
}

/// What the key or the month allow.
enum Reserved {
    /// The bureau is to be asked now.
    Ask,
    /// The key was answered before.
    Answered(GetCreditScoreResponse),
    /// The attempt of this key got no answer.
    NoAnswer,
}

fn view(
    score: i32,
    scale: i32,
    as_of: &str,
    factors: &str,
) -> Result<GetCreditScoreResponse, Fault> {
    let factor_codes = factors
        .split(' ')
        .filter(|code| !code.is_empty())
        .map(|code| Code::parse(code).map_err(|_| Fault::Damaged("factor")))
        .collect::<Result<_, _>>()?;
    Ok(GetCreditScoreResponse {
        score: u32::try_from(score).map_err(|_| Fault::Damaged("score"))?,
        scale: u32::try_from(scale).map_err(|_| Fault::Damaged("scale"))?,
        as_of: day(as_of)?,
        factor_codes,
    })
}

/// The report in its stored form, or nothing where it is not usable: about somebody else,
/// beyond its scale or with a factor outside [`FACTOR_CODES`].
fn usable(report: &BureauReport, party: PartyId) -> Option<(i32, i32, String, String)> {
    let fits = report.party == party
        && (1..=HIGHEST_SCALE).contains(&report.scale)
        && report.score <= report.scale
        && report.factors.len() <= 20
        && report
            .factors
            .iter()
            .all(|code| FACTOR_CODES.contains(&code.as_str()));
    if !fits {
        return None;
    }
    Some((
        i32::try_from(report.score).ok()?,
        i32::try_from(report.scale).ok()?,
        report.as_of.to_string(),
        report.factors.join(" "),
    ))
}

/// Finds what the key has done, or reserves a view of the month.
async fn reserve(tx: &mut Tx<'_>, of: &Attempt) -> Result<Reserved, Fault> {
    let id = of.party.to_string();
    hold(tx, &id, of.number).await?;
    let key = tx
        .optional::<ScoreKey>((&of.caller, &of.key, &of.now))
        .await?;
    if let Some((content, state, score, scale, as_of, factors, recent)) = key {
        if content != of.content {
            return Err(Fault::General(GeneralError::KeyReused));
        }
        return match (state.as_str(), score, scale, as_of, factors) {
            ("shown", Some(score), Some(scale), Some(as_of), Some(factors)) => {
                Ok(Reserved::Answered(view(score, scale, &as_of, &factors)?))
            }
            // Its figures gave way to a later view.
            ("shown", ..) => Err(Fault::changed()),
            ("asked", ..) if recent => Err(Fault::General(GeneralError::StillRunning {
                after: Duration::from_secs(1),
            })),
            // The program died while it asked: the bureau is not asked again for this key.
            ("asked", ..) => {
                tx.run::<ScoreFailed>((&of.caller, &of.key)).await?;
                Ok(Reserved::NoAnswer)
            }
            _ => Ok(Reserved::NoAnswer),
        };
    }
    let used = tx.optional::<ScoreUsed>((&id, &of.month, &of.now)).await?;
    let used = used.ok_or(Fault::Damaged("count"))?.0;
    if used >= i64::from(of.allowed) {
        return Err(InsightError::ScoreLimit.into());
    }
    let params = (
        &*of.caller,
        &*of.key,
        &*of.content,
        &*id,
        of.number,
        &*of.month,
        &*of.now,
        of.allowed,
    );
    tx.run::<ScoreAsk>(params).await?;
    Ok(Reserved::Ask)
}

impl InsightModule {
    /// The consent to see a score: the person is of age, which must be answered, and consents to
    /// the bureau request.
    async fn may_see(&self, party: PartyId) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "of_age", Moment::BeforeChange));
        if self.in_time(self.others.minor(party)).await? {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "bureau_consent", Moment::BeforeChange));
        match self.in_time(self.others.bureau_consent(party)).await {
            Ok(true) => Ok(()),
            _ => Err(InsightError::BureauConsentRequired.into()),
        }
    }

    async fn last_view(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<GetCreditScoreResponse, Fault> {
        let person = party.to_string();
        let row = ctx
            .read_boxed(|rx| {
                let person = person.clone();
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<ScoreLast>((&person,)).await?) })
            })
            .await?;
        let (score, scale, as_of, factors) = row.ok_or_else(Fault::not_found)?;
        view(score, scale, &as_of, &factors)
    }

    /// Refuses a key that stands for a view with another content.
    async fn key_is_free(&self, ctx: &mut Context, of: &Attempt) -> Result<(), Fault> {
        let row = ctx
            .read_boxed(|rx| {
                let of = of.clone();
                Box::pin(async move {
                    let params = (&*of.caller, &*of.key, &*of.now);
                    Ok::<_, Fault>(rx.optional::<ScoreKey>(params).await?)
                })
            })
            .await?;
        match row {
            Some(row) if row.0 != of.content => Err(Fault::General(GeneralError::KeyReused)),
            _ => Ok(()),
        }
    }

    /// Writes how the attempt ended: with a view, or without an answer.
    async fn finish(
        &self,
        ctx: &mut Context,
        of: &Attempt,
        report: Option<(i32, i32, String, String)>,
    ) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "store", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
            let (of, report) = (of.clone(), report.clone());
            Box::pin(async move {
                let id = of.party.to_string();
                hold(tx, &id, of.number).await?;
                let Some((score, scale, as_of, factors)) = report else {
                    tx.run::<ScoreFailed>((&of.caller, &of.key)).await?;
                    return Ok(());
                };
                tx.run::<ScoreForget>((&id,)).await?;
                let params = (&*of.caller, &*of.key, score, scale, &*as_of, &*factors);
                // Another attempt may have given this one up meanwhile.
                tx.optional::<ScoreShown>(params)
                    .await?
                    .ok_or_else(Fault::changed)?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "store", Moment::AfterChange));
        Ok(())
    }

    /// The number of the consent under which a result may be written now.
    async fn allowed_now(&self, ctx: &mut Context, party: PartyId) -> Result<i64, Fault> {
        let standing = self.standing(FLOW, party).await;
        let found = self.analysis(ctx, &party.to_string()).await?;
        require(&found, standing)
    }

    fn attempt(
        &self,
        admitted: &Admitted<op::GetCreditScore>,
        request: &GetCreditScoreRequest,
        (party, number): (PartyId, i64),
    ) -> Result<Attempt, Fault> {
        let scope = admitted.scope().ok_or(Fault::invalid("idempotency_key"))?;
        let asked = format!("{} {}", op::GetCreditScore::OPERATION.name, request.write());
        Ok(Attempt {
            party,
            number,
            caller: scope.principal,
            key: scope.key,
            content: hex(digest(&SHA256, asked.as_bytes()).as_ref()),
            month: self.today()?.first_of_month().to_string(),
            now: self.clock.now().to_string(),
            allowed: i32::try_from(self.settings.score_per_month)
                .map_err(|_| Fault::Damaged("setting"))?,
        })
    }

    pub(crate) async fn score(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetCreditScore>,
        request: &GetCreditScoreRequest,
    ) -> Result<GetCreditScoreResponse, Fault> {
        let party = session_party(admitted)?;
        let number = self.allowed_now(ctx, party).await?;
        self.may_see(party).await?;
        let of = self.attempt(admitted, request, (party, number))?;
        if !request.refresh {
            self.key_is_free(ctx, &of).await?;
            return self.last_view(ctx, party).await;
        }
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "reserve", Moment::BeforeChange));
        let reserved = ctx
            .transaction_boxed(Cause::operation(FLOW), |tx| {
                let of = of.clone();
                Box::pin(async move { reserve(tx, &of).await })
            })
            .await?;
        match reserved {
            Reserved::Answered(first) => return Ok(first),
            Reserved::NoAnswer => return Err(InsightError::ScoreUnavailable.into()),
            Reserved::Ask => {}
        }
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "bureau", Moment::BeforeChange));
        let named = format!("insight.score.{}", of.key);
        let answer = self.in_time(self.others.bureau_report(party, &named)).await;
        let report = answer.ok().and_then(|report| usable(&report, party));
        // The consent may have ended while the bureau was asked.
        if self.allowed_now(ctx, party).await? != number {
            return Err(Fault::no_consent());
        }
        self.may_see(party).await?;
        let Some(report) = report else {
            self.finish(ctx, &of, None).await?;
            return Err(InsightError::ScoreUnavailable.into());
        };
        let answer = view(report.0, report.1, &report.2, &report.3)?;
        self.finish(ctx, &of, Some(report)).await?;
        Ok(answer)
    }
}
