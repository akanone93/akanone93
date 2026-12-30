// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Counts of access by group and task without any person (`RCH-080`), and the daily check for
//! a group that is behind (`RCH-081`).

use std::collections::BTreeMap;

use kit_contract::{Code, Language, Refusal};
use kit_db::Reason;
use kit_db::{Cause, Context, DbError, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::CalendarDate;
use kit_jobs::Plan;

use crate::fault::{Fault, refusal};
use crate::queries::{CountAccess, ListAccess, RecentAccess};
use crate::settings::GapSettings;
use crate::tell::tell;
use crate::{
    GetAccessMeasuresRequest, GetAccessMeasuresResponse, ReachAccessGapFound, ReachAccessMeasure,
    ReachError, ReachEvent, ReachMode, ReachModule, Storage,
};

/// A group of fewer tries on a day is not shown.
const SMALLEST: i64 = 10;

/// The list of staff under which a gap stands.
const GAP: Plan = Plan::new("reach.AccessGap");

/// Where a try was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// The app.
    App,
    /// USSD.
    Ussd,
    /// A portal.
    Portal,
}

/// The key tasks that are counted, and a visit, by which customers are counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "each is named by its word")]
pub enum Task {
    Visit,
    Send,
    Pay,
    Cash,
    SignUp,
    Complaint,
    Balance,
    Airtime,
    BlockCard,
}

/// What happened with a try.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// It began.
    Started,
    /// It reached its end.
    Succeeded,
    /// It was given up.
    Abandoned,
}

/// One step of one try, with the group it belongs to and nobody's ID.
#[derive(Clone, Debug)]
pub struct Measure {
    /// The language.
    pub language: Language,
    /// The mode.
    pub mode: ReachMode,
    /// The channel.
    pub channel: Channel,
    /// A screen reader is in use.
    pub screen_reader: bool,
    /// The person has given the consent purpose `insights`.
    pub insights: bool,
    /// The task.
    pub task: Task,
    /// What happened.
    pub step: Step,
}

impl Channel {
    const fn code(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Ussd => "ussd",
            Self::Portal => "portal",
        }
    }
}

impl Task {
    const fn code(self) -> &'static str {
        match self {
            Self::Visit => "visit",
            Self::Send => "send",
            Self::Pay => "pay",
            Self::Cash => "cash",
            Self::SignUp => "sign_up",
            Self::Complaint => "complaint",
            Self::Balance => "balance",
            Self::Airtime => "airtime",
            Self::BlockCard => "block_card",
        }
    }
}

type Recent = (String, String, String, String, bool, i64, i64, String);

/// A group that is behind the others in a task.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Gap {
    task: String,
    group: String,
    points: u32,
}

/// Every group whose success rate is more than the threshold below that of all others in the
/// task, with enough tries. Whole numbers only.
fn gaps(rows: &[Recent], settings: GapSettings) -> Vec<Gap> {
    let mut all: BTreeMap<&str, (i128, i128)> = BTreeMap::new();
    let mut groups: BTreeMap<(&str, String), (i128, i128)> = BTreeMap::new();
    for (task, language, mode, channel, reader, started, succeeded, _) in rows {
        let add = |sum: &mut (i128, i128)| {
            sum.0 = sum.0.saturating_add(i128::from(*started));
            // A success can be counted on another day than its start.
            sum.1 = sum.1.saturating_add(i128::from(*succeeded));
        };
        add(all.entry(task).or_default());
        let reader = if *reader { "yes" } else { "no" };
        for group in [
            format!("language:{language}"),
            format!("mode:{mode}"),
            format!("channel:{channel}"),
            format!("screen_reader:{reader}"),
        ] {
            add(groups.entry((task, group)).or_default());
        }
    }
    let behind = |((task, group), (tries, good)): ((&str, String), (i128, i128))| {
        let (all_tries, all_good) = all.get(task).copied()?;
        let (rest, rest_good) = (all_tries.checked_sub(tries)?, all_good.checked_sub(good)?);
        let (good, rest_good) = (good.min(tries), rest_good.min(rest));
        if tries < i128::from(settings.sample) || rest <= 0 || tries <= 0 {
            return None;
        }
        // The difference of the two rates, times both numbers of tries.
        let apart = rest_good
            .checked_mul(tries)?
            .checked_sub(good.checked_mul(rest)?)?
            .checked_mul(100)?;
        let whole = rest.checked_mul(tries)?;
        let limit = whole.checked_mul(i128::from(settings.threshold_points))?;
        (apart > limit).then(|| Gap {
            task: task.to_owned(),
            group,
            points: u32::try_from(apart.checked_div(whole).unwrap_or(0)).unwrap_or(u32::MAX),
        })
    };
    groups.into_iter().filter_map(behind).collect()
}

/// Raises one fault for staff, once a day, and says it as an event.
async fn raise(tx: &mut Tx<'_>, day: &str, gap: &Gap) -> Result<bool, Fault> {
    let key = format!("{day}:{}:{}", gap.task, gap.group);
    let reason = Reason::new("access_gap");
    if !kit_jobs::report(tx, Storage, &GAP, &key, &[], reason).await? {
        return Ok(false);
    }
    let code = |text: &str| Code::parse(text).map_err(|_| Fault::Damaged("code"));
    let event = ReachEvent::AccessGapFound(ReachAccessGapFound {
        task: code(&gap.task)?,
        group_code: code(&gap.group)?,
        difference: gap.points,
    });
    tell(tx, day, event).await?;
    Ok(true)
}

impl ReachModule {
    /// Counts one step of a try. A screen reader is counted only with the consent.
    ///
    /// # Errors
    /// The database has not answered or does not take the word.
    pub async fn count_access(
        &self,
        ctx: &mut Context,
        measure: &Measure,
    ) -> Result<(), Refusal<ReachError>> {
        let reader = measure.screen_reader && measure.insights;
        let one = |step| i64::from(measure.step == step);
        let counts = (
            one(Step::Started),
            one(Step::Succeeded),
            one(Step::Abandoned),
        );
        let boundary = Boundary::new("reach.CountAccess", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("reach.CountAccess"), |tx| {
            Box::pin(async move {
                let params = (
                    measure.language.as_str(),
                    measure.mode.code(),
                    measure.channel.code(),
                    reader,
                    measure.task.code(),
                    counts.0,
                    counts.1,
                    counts.2,
                );
                tx.run::<CountAccess>(params).await?;
                Ok::<_, DbError>(())
            })
        })
        .await
        .map_err(|error| refusal(error.into()))
    }

    /// The daily check: how many gaps were raised now that were not raised today.
    ///
    /// # Errors
    /// The settings cannot be told or are outside their bounds, or the database has not
    /// answered.
    pub async fn check_access_gaps(&self, ctx: &mut Context) -> Result<u32, Refusal<ReachError>> {
        let settings = self.configuration.gap().filter(|s| {
            (2..=20).contains(&s.threshold_points) && (50..=10_000).contains(&s.sample)
        });
        let settings = settings.ok_or(GeneralError::StoppedForSafety)?;
        let boundary = Boundary::new("reach.CheckAccessGaps", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let found = ctx
            .transaction_boxed(Cause::operation("reach.CheckAccessGaps"), |tx| {
                Box::pin(async move {
                    let rows = tx.all::<RecentAccess>(()).await?;
                    let Some(day) = rows.first().map(|row| row.7.clone()) else {
                        return Ok::<_, DbError>(Ok(0_u32));
                    };
                    let mut raised = 0_u32;
                    for gap in gaps(&rows, settings) {
                        match raise(tx, &day, &gap).await {
                            Ok(new) => raised = raised.saturating_add(u32::from(new)),
                            Err(fault) => return Ok(Err(fault)),
                        }
                    }
                    Ok(Ok(raised))
                })
            })
            .await;
        found
            .map_err(Fault::Database)
            .and_then(|found| found)
            .map_err(refusal)
    }

    pub(crate) async fn access_measures(
        &self,
        ctx: &mut Context,
        request: GetAccessMeasuresRequest,
    ) -> Result<GetAccessMeasuresResponse, Refusal<ReachError>> {
        read_measures(ctx, request.from, request.to)
            .await
            .map_err(refusal)
    }
}

async fn read_measures(
    ctx: &mut Context,
    from: CalendarDate,
    to: CalendarDate,
) -> Result<GetAccessMeasuresResponse, Fault> {
    if to < from {
        return Err(Fault::invalid("to"));
    }
    let (from, to) = (from.to_string(), to.to_string());
    let rows = ctx
        .read_boxed(|rx| {
            let (from, to) = (from.clone(), to.clone());
            Box::pin(async move { rx.all::<ListAccess>((&from, &to, SMALLEST)).await })
        })
        .await?;
    let damaged = || Fault::Damaged("measure");
    let count = |n: i64| u32::try_from(n).unwrap_or(u32::MAX);
    let measures = rows.into_iter().map(|row| {
        let (language, mode, channel, screen_reader, task, started, succeeded, abandoned) = row;
        Ok(ReachAccessMeasure {
            language: Language::parse(&language).map_err(|_| damaged())?,
            mode_code: Code::parse(&mode).map_err(|_| damaged())?,
            channel_code: Code::parse(&channel).map_err(|_| damaged())?,
            screen_reader,
            task_code: Code::parse(&task).map_err(|_| damaged())?,
            started: count(started),
            succeeded: count(succeeded),
            abandoned: count(abandoned),
        })
    });
    let measures = measures.collect::<Result<_, Fault>>()?;
    Ok(GetAccessMeasuresResponse { measures })
}
