// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The work of the waves that no request does: the watched figures and the stop, the places
//! of the customers, the invitations and the reports after the last wave.

use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;
use serde_json::{Value, json};

use crate::fault::{DAMAGED, Fault};
use crate::module::MigrationModule;
use crate::ports::{Cohort, Figures, Member, Notice, Report};
use crate::queries::{
    AddReading, AddReport, ClearAlert, Invited, MarkInvited, MarkReported, PendingAlert,
    PlaceMembers, RunningWave, Uninvited, Unplaced, UnsentReports,
};
use crate::secrets::hex;
use crate::waves::{Cause as Why, halted, stop};
use crate::{MigrationError, Refusal};

const CAUSE: &str = "migration.Rollout";

fn known(value: Option<u32>) -> Option<i32> {
    value.map(|value| i32::try_from(value).unwrap_or(i32::MAX))
}

fn read_back(value: Option<i32>) -> Option<u32> {
    value.and_then(|value| u32::try_from(value).ok())
}

impl MigrationModule {
    /// The check code of the notice of this party and wave.
    fn check_code(&self, party: PartyId, wave: u8) -> String {
        let mark = self.keys.mark("notice", &[&party.to_bytes(), &[wave]]);
        hex(mark.first_chunk::<5>().map_or(&[], <[u8; 5]>::as_slice))
    }

    /// Whether a notice with this code was sent by the institution to this party (MIG-076).
    ///
    /// # Errors
    ///
    /// An error of the database.
    pub async fn notice_is_ours(
        &self,
        ctx: &mut Context,
        party: PartyId,
        wave: u8,
        code: &str,
    ) -> Result<bool, Refusal<MigrationError>> {
        let text = party.to_string();
        let sent: Result<bool, Fault> = ctx
            .read_boxed(|rx| {
                let text = &text;
                Box::pin(async move { Ok(rx.optional::<Invited>((text,)).await? == Some((true,))) })
            })
            .await;
        let sent = sent.map_err(crate::fault::refusal)?;
        Ok(sent && self.check_code(party, wave) == code)
    }

    /// The row of a party in the waves: its hash of party and region (MIG-071).
    pub(crate) fn places(&self, members: &[Member]) -> String {
        let rows: Vec<Value> = members
            .iter()
            .map(|member| {
                let parts = [&member.party.to_bytes()[..], member.region.as_bytes()];
                let mark = self.keys.mark("wave", &parts);
                let first = mark.first_chunk::<8>().copied().unwrap_or([0xff; 8]);
                let slot = u64::from_be_bytes(first) % 1_000_000;
                let cohort = match member.cohort {
                    Cohort::Staff => "staff",
                    Cohort::Friend => "friend",
                    Cohort::Other => "other",
                };
                json!({"party": member.party.to_string(), "region": member.region,
                    "slot": slot, "cohort": cohort})
            })
            .collect();
        Value::from(rows).to_string()
    }

    /// One pass over the waves.
    pub(crate) async fn roll(&self, ctx: &mut Context) -> Result<(), Fault> {
        self.watch(ctx).await?;
        self.place(ctx).await?;
        self.invite(ctx).await?;
        self.reports(ctx).await
    }

    /// MIG-072, MIG-073: the figures are read; one past its limit stops the invitations.
    async fn watch(&self, ctx: &mut Context) -> Result<(), Fault> {
        // Figures that are not answered are not written: the last ones grow old and close.
        if let Ok(figures) = self.ports.launch.figures().await {
            self.boundaries.step_boundary(Boundary::new(
                "migration.rollout",
                "watch 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation(CAUSE), |tx| {
                Box::pin(async move {
                    let f = figures;
                    let params = (
                        f.money_differences.map(i64::from),
                        f.high_incidents.map(i64::from),
                        known(f.success_ppm),
                        known(f.crash_ppm),
                        known(f.complaints_ppm),
                        known(f.support_ppm),
                    );
                    tx.run::<AddReading>(params).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        self.boundaries.step_boundary(Boundary::new(
            "migration.rollout",
            "watch 2",
            Moment::BeforeChange,
        ));
        let alert = ctx
            .transaction_boxed(Cause::operation(CAUSE), |tx| {
                Box::pin(async move {
                    let was = halted(tx).await?;
                    if let Some((wave, _, fault)) = tx.optional::<RunningWave>(()).await?
                        && !matches!(fault.as_str(), "" | "unknown")
                    {
                        stop(tx, wave, Why::Figure(&fault), was).await?;
                    }
                    Ok::<_, Fault>(tx.optional::<PendingAlert>(()).await?)
                })
            })
            .await?;
        let Some((wave, figure)) = alert else {
            return Ok(());
        };
        let number = u8::try_from(wave).map_err(|_| DAMAGED)?;
        if self.ports.launch.alert(number, &figure).await.is_ok() {
            self.boundaries.step_boundary(Boundary::new(
                "migration.rollout",
                "watch 3",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation(CAUSE), |tx| {
                let figure = &figure;
                Box::pin(async move {
                    tx.run::<ClearAlert>((wave, figure)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }

    fn limit(&self) -> i64 {
        i64::from(self.settings.batch().clamp(1, 10_000))
    }

    /// Every customer that was taken over gets its place, before any wave asks for it.
    async fn place(&self, ctx: &mut Context) -> Result<(), Fault> {
        let limit = self.limit();
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<Unplaced>((limit,)).await?) })
            })
            .await?;
        if rows.is_empty() {
            return Ok(());
        }
        let parties = rows
            .iter()
            .map(|row| PartyId::parse(&row.0).map_err(|_| DAMAGED))
            .collect::<Result<Vec<_>, _>>()?;
        let Ok(members) = self.ports.launch.members(&parties).await else {
            return Ok(());
        };
        let asked: Vec<Member> = members
            .into_iter()
            .filter(|member| parties.contains(&member.party))
            .collect();
        let rows = self.places(&asked);
        self.boundaries.step_boundary(Boundary::new(
            "migration.rollout",
            "place",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(CAUSE), |tx| {
            let rows = &rows;
            Box::pin(async move {
                tx.run::<PlaceMembers>((rows,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn invite(&self, ctx: &mut Context) -> Result<(), Fault> {
        let limit = self.limit();
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<Uninvited>((limit,)).await?) })
            })
            .await?;
        let Some(&(_, wave)) = rows.first() else {
            return Ok(());
        };
        let number = u8::try_from(wave).map_err(|_| DAMAGED)?;
        let notices = rows
            .iter()
            .map(|(party, _)| {
                let party = PartyId::parse(party).map_err(|_| DAMAGED)?;
                Ok(Notice {
                    party,
                    wave: number,
                    check_code: self.check_code(party, number),
                })
            })
            .collect::<Result<Vec<_>, Fault>>()?;
        if self.ports.launch.invite(&notices).await.is_err() {
            return Ok(());
        }
        let parties: Vec<&str> = rows.iter().map(|row| row.0.as_str()).collect();
        let parties = json!(parties).to_string();
        self.boundaries.step_boundary(Boundary::new(
            "migration.rollout",
            "invite",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(CAUSE), |tx| {
            let parties = &parties;
            Box::pin(async move {
                tx.run::<MarkInvited>((parties, wave)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// MIG-075: a report of each day after the last wave.
    async fn reports(&self, ctx: &mut Context) -> Result<(), Fault> {
        let days =
            i32::try_from(self.settings.hypercare_days().clamp(14, 90)).map_err(|_| DAMAGED)?;
        self.boundaries.step_boundary(Boundary::new(
            "migration.rollout",
            "reports 1",
            Moment::BeforeChange,
        ));
        let rows = ctx
            .transaction_boxed(Cause::operation(CAUSE), |tx| {
                Box::pin(async move {
                    tx.run::<AddReport>((days,)).await?;
                    Ok::<_, Fault>(tx.all::<UnsentReports>(()).await?)
                })
            })
            .await?;
        for (day, success, complaints, differences, support) in rows {
            let report = Report {
                day: day.clone(),
                figures: Figures {
                    money_differences: differences.and_then(|d| u32::try_from(d).ok()),
                    success_ppm: read_back(success),
                    complaints_ppm: read_back(complaints),
                    support_ppm: read_back(support),
                    ..Figures::default()
                },
            };
            if self.ports.launch.report(&report).await.is_err() {
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "migration.rollout",
                "reports 2",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation(CAUSE), |tx| {
                let day = &day;
                Box::pin(async move {
                    tx.run::<MarkReported>((day,)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }
}
