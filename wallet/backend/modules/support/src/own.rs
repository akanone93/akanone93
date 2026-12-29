// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a complaint meets after its answer: reopening (SUP-047), the own list (SUP-051), the
//! claim of staff (SUP-049) and the monthly report (SUP-050).

use kit_contract::{Admitted, Code, Refusal, Token};
use kit_db::{At, Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::{ComplaintId, Instant, StaffId};

use crate::case_view::number_of;
use crate::cases::{case_ref, opener};
use crate::complaint::{changed, deadline};
use crate::convo::owner;
use crate::fault::Fault;
use crate::once::Once;
use crate::queries::{
    AddStep, AssignCase, ClaimCase, ListOwnCaseRows, OpenSame, QueueCase, ReopenCase, Report,
};
use crate::seal::note_text;
use crate::secrets::masked;
use crate::{
    ListOwnCasesRequest, ListOwnCasesResponse, Ports, ReopenComplaintRequest,
    ReopenComplaintResponse, SupportCase, SupportError, SupportModule, op,
};

/// Cases of one page.
const PAGE: usize = 100;

/// The complaints of one category, root cause and outcome that were received in a time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportRow {
    /// Category.
    pub category: String,
    /// Root cause, where one is recorded.
    pub root_cause: Option<String>,
    /// Outcome, where there is one.
    pub outcome: Option<String>,
    /// How many.
    pub complaints: i64,
    /// How many of them were reopened.
    pub reopened: i64,
    /// How many of them were answered.
    pub answered: i64,
    /// Seconds from receipt to answer, added up over those answered.
    pub seconds_to_answer: i64,
}

/// A page token: whether the last case was done, and its row.
fn place(token: Option<&Token>) -> Result<(bool, RowId), Fault> {
    let Some(token) = token else {
        return Ok((false, RowId::new([0xff; 16])));
    };
    let bad = || Fault::invalid("pageToken");
    let (done, hex) = token.as_str().split_once('.').ok_or_else(bad)?;
    let id = u128::from_str_radix(hex, 16).map_err(|_| bad())?;
    let done = match done {
        "0" => false,
        "1" => true,
        _ => return Err(bad()),
    };
    Ok((done, RowId::new(id.to_be_bytes())))
}

fn token_at(done: bool, row: RowId) -> Result<Token, Fault> {
    let id = u128::from_be_bytes(*row.as_bytes());
    let text = format!("{}.{id:032x}", u8::from(done));
    Token::parse(&text).map_err(|_| Fault::Damaged("token"))
}

impl<P: Ports> SupportModule<P> {
    pub(crate) async fn reopen_complaint_now(
        &self,
        tx: &mut kit_db::Tx<'_>,
        admitted: &Admitted<op::ReopenComplaint>,
        request: ReopenComplaintRequest,
    ) -> Result<ReopenComplaintResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let principal = admitted.principal();
        let id = request.complaint_id;
        let row = self.own_case(tx, principal, id).await?;
        match (row.state.as_str(), row.outcome.as_deref()) {
            ("answered", _) => {}
            // The window passed and the case was closed with its answer.
            ("closed", outcome) if outcome != Some("withdrawn") => {
                return Err(SupportError::ReopenTooLate.into());
            }
            _ => return Err(changed()),
        }
        if let Some((number,)) = tx.optional::<OpenSame>((row.id,)).await? {
            let number = number_of(&number)?;
            return Err(SupportError::ComplaintAlreadyOpen { number }.into());
        }
        let category = deadline(&settings, &row.category).ok_or_else(Fault::unanswered)?;
        // `support.reopenTime`: at most the deadline, else half of it.
        let days = settings.reopen_days.unwrap_or(category.days / 2);
        let days = days.min(category.days).max(1);
        let calendar = settings.calendar.as_ref().ok_or_else(Fault::unanswered)?;
        let now = self.clock.now();
        let due = crate::dates::due(calendar, now, days, category.business_days)
            .ok_or_else(Fault::unanswered)?;
        let by = principal.name();
        if tx.run::<ReopenCase>((row.id, At(due), &by)).await? == 0 {
            return Err(SupportError::ReopenTooLate.into());
        }
        let reason = masked(note_text(&request.reason), None);
        self.add_statement(tx, row.id, "customer", "reopen", &reason, None)
            .await?;
        tx.run::<QueueCase>((&[row.id], "queue", "high", "reopened", None))
            .await?;
        let complaint = self.view_of_case(tx, row.id).await?;
        let answer = ReopenComplaintResponse { complaint };
        once.keep_about(&self.keys, tx, row.id, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn list_own_cases_now(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListOwnCases>,
        request: ListOwnCasesRequest,
    ) -> Result<ListOwnCasesResponse, Fault> {
        let (owner, _) = owner(admitted.principal())?;
        let (done, after) = place(request.page_token.as_ref())?;
        let mut rows = ctx
            .read_boxed(|rx| {
                let owner = owner.clone();
                Box::pin(async move {
                    let params = (&*owner, done, after);
                    Ok::<_, Fault>(rx.all::<ListOwnCaseRows>(params).await?)
                })
            })
            .await?;
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        let next = rows.last().filter(|_| more);
        let next_page_token = next.map(|r| token_at(r.5, r.0)).transpose()?;
        let mut cases = Vec::new();
        for (id, number, state, level, due, _, by, what) in rows {
            let damaged = || Fault::Damaged("case");
            let (kind, case_id) = case_ref(&what, id)?;
            cases.push(SupportCase {
                kind,
                case_id,
                number: number_of(&number)?,
                state: Code::parse(&state).map_err(|_| damaged())?,
                due_at: due.0,
                level: u32::try_from(level).map_err(|_| damaged())?,
                team: None,
                opened_by: opener(by.as_deref())?,
            });
        }
        Ok(ListOwnCasesResponse {
            cases,
            next_page_token,
        })
    }

    /// A member of staff has claimed the queue item, or the case is given to them; the program
    /// tells it here. Who is complained about, or concerned, is refused, and the try stays
    /// recorded.
    ///
    /// # Errors
    /// `HandlerExcluded` for such a person, general refusals for another state.
    pub async fn assigned(
        &self,
        ctx: &mut Context,
        complaint: ComplaintId,
        staff: StaffId,
    ) -> Result<(), Refusal<SupportError>> {
        self.boundaries.step_boundary(Boundary::new(
            "support.own",
            "assigned 1",
            Moment::BeforeChange,
        ));
        let done = ctx
            .transaction_boxed(Cause::operation("support.Assigned"), |tx| {
                Box::pin(async move {
                    let row = self.locked_case(tx, complaint).await?;
                    let by = staff.to_string();
                    let kept_out = self.excluded(staff, &row).await?
                        || match self.not_conflicted(staff, row.party).await {
                            Ok(()) => false,
                            Err(Fault::General(kit_errors::GeneralError::NotFound)) => true,
                            Err(other) => return Err(other),
                        };
                    if kept_out {
                        tx.run::<AddStep>((row.id, "assignment_refused", &by, None))
                            .await?;
                        return Ok(false);
                    }
                    let claimed = tx.run::<ClaimCase>((row.id, &by)).await?;
                    if claimed == 0 && tx.run::<AssignCase>((row.id, &by)).await? == 0 {
                        return Err(changed());
                    }
                    Ok::<_, Fault>(true)
                })
            })
            .await?;
        if done {
            Ok(())
        } else {
            Err(SupportError::HandlerExcluded.into())
        }
    }

    /// Numbers, times, outcomes, reopened and root causes of the complaints received from
    /// `from` until before `to`, for `reporting` (SUP-050). No personal data.
    ///
    /// # Errors
    /// Of the database.
    pub async fn monthly_report(
        &self,
        ctx: &mut Context,
        from: Instant,
        to: Instant,
    ) -> Result<Vec<ReportRow>, Refusal<SupportError>> {
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<Report>((At(from), At(to))).await?) })
            })
            .await?;
        let rows = rows.into_iter().map(|row| ReportRow {
            category: row.0,
            root_cause: row.1,
            outcome: row.2,
            complaints: row.3,
            reopened: row.4,
            answered: row.5,
            seconds_to_answer: row.6,
        });
        Ok(rows.collect())
    }
}
