// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The hourly and daily rules over completed movements (`RSK-080`, `RSK-081`). A period is
//! one transaction: its movements are claimed, its alerts written and its end noted
//! together, so a stopped run is repeated for its own period and nothing is there twice.

use kit_flow::{Boundary, Moment};
use std::sync::Arc;

use kit_contract::{Code, UuidText};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_ids::{CaseId, Instant};

use crate::cases::{self, Derived, New};
use crate::condition::Facts;
use crate::fault::Fault;
use crate::once::uuid;
use crate::queries::{
    ClaimDaily, ClaimHourly, LockSubjects, MonitorFrom, PutAlert, PutRun, RatingOf, SignalValues,
    SoonerCase,
};
use crate::release::InForce;
use crate::rules::{Grain, Rule};
use crate::signals::signal;
use crate::{RiskAlertRaised, RiskEvent, RiskModule, Settings};

/// The end of the period that holds this moment, in the time zone of the institution.
fn end_of(ms: i64, grain: Grain, zone: i64) -> i64 {
    let length = grain.seconds().saturating_mul(1_000);
    let zone = zone.saturating_mul(1_000);
    let start = ms
        .saturating_add(zone)
        .div_euclid(length)
        .saturating_mul(length);
    start.saturating_sub(zone).saturating_add(length)
}

fn instant(ms: i64) -> Result<At, Fault> {
    Instant::from_unix_millis(ms)
        .map(At)
        .map_err(|_| Fault::Damaged)
}

/// The next period that has movements and whose run is due.
async fn next(tx: &mut Tx<'_>, settings: &Settings, grain: Grain) -> Result<Option<i64>, Fault> {
    let found = tx.optional::<MonitorFrom>((grain.word(),)).await?;
    let (last, oldest, now) = found.ok_or(Fault::Damaged)?;
    let Some(oldest) = oldest else {
        return Ok(None);
    };
    let zone = i64::from(settings.zone_offset_seconds);
    let after = last.map(|l| {
        l.0.unix_millis()
            .saturating_add(grain.seconds().saturating_mul(1_000))
    });
    let end = end_of(oldest.0.unix_millis(), grain, zone).max(after.unwrap_or(i64::MIN));
    let delay = match grain {
        Grain::Hourly => settings.monitoring.hourly_delay,
        Grain::Daily => settings.monitoring.daily_delay,
    };
    let due = end.saturating_add(i64::from(delay).saturating_mul(1_000));
    Ok((now.0.unix_millis() >= due).then_some(end))
}

/// Every rule and subject that matches at the end of the period, read in one statement.
async fn matches<'a>(
    tx: &mut Tx<'_>,
    settings: &Settings,
    rules: &[&'a Rule],
    subjects: &[String],
    end: i64,
) -> Result<Vec<(&'a Rule, String)>, Fault> {
    let mut fields = Vec::new();
    for rule in rules {
        rule.when.fields(&mut fields);
    }
    fields.sort_unstable();
    fields.dedup();
    let wanted: Vec<_> = subjects
        .iter()
        .flat_map(|s| {
            fields
                .iter()
                .filter_map(move |f| signal(f).map(|sig| (s, *f, sig)))
        })
        .collect();
    let codes: Vec<String> = wanted.iter().map(|w| w.2.code.to_owned()).collect();
    let keys: Vec<String> = wanted.iter().map(|w| w.0.clone()).collect();
    let windows: Vec<i64> = wanted.iter().map(|w| w.2.seconds).collect();
    let measures: Vec<String> = wanted.iter().map(|w| w.2.measure.to_owned()).collect();
    // The last moment of the period, so that the window ends with it.
    let at = instant(end.saturating_sub(1))?;
    let params = (
        &*codes,
        &*keys,
        &*windows,
        &*measures,
        Some(at),
        settings.zone_offset_seconds,
        settings.distinct_max,
    );
    let values = tx.all::<SignalValues>(params).await?;
    let mut found = Vec::new();
    for subject in subjects {
        let mut facts = Facts::default();
        for (place, value) in &values {
            let index = usize::try_from(place.saturating_sub(1)).map_err(|_| Fault::Damaged)?;
            let (of, field, _) = wanted.get(index).ok_or(Fault::Damaged)?;
            if *of == subject {
                facts.number(field, *value);
            }
        }
        let holds = |r: &&&Rule| r.when.eval(&facts).unwrap_or(r.unknown_matches);
        found.extend(rules.iter().filter(holds).map(|r| (*r, subject.clone())));
    }
    Ok(found)
}

/// Adds the alert to the open case of its kind, or opens one (`RSK-081`).
async fn raise(
    tx: &mut Tx<'_>,
    settings: &Settings,
    rule: &Rule,
    kind: &str,
    subject: &str,
    (grain, start, end): (Grain, At, At),
) -> Result<(), Fault> {
    let key = format!("{}|{subject}", rule.id);
    let period = format!("{}|{}", grain.word(), end.0);
    let id = RowId::new(CaseId::derived(&key, &period)?.to_bytes());
    let case = RowId::new(CaseId::derived(&period, &key)?.to_bytes());
    let rated = tx.optional::<RatingOf>((subject,)).await?;
    // A person without a rating is no known low risk.
    let high = rated.is_none_or(|r| matches!(&*r.0, "high" | "prohibited"));
    let seconds = settings.cases.alert_deadline(kind, high);
    let new = New {
        id: case,
        kind,
        subject,
        party: subject.starts_with("pty_").then_some(subject),
        parties: &[],
        seconds,
    };
    let case = cases::open(tx, settings, new).await?;
    let case = RowId::new(case.to_bytes());
    // An alert that joins an open case waits no longer than its own severity allows.
    tx.run::<SoonerCase>((case, seconds)).await?;
    let params = (id, &*rule.id, subject, start, end, case, grain.word());
    let added = tx.optional::<PutAlert>(params).await?;
    if added.is_some_and(|r| r.0) {
        let event = RiskEvent::AlertRaised(RiskAlertRaised {
            alert_id: UuidText::parse(&uuid(id)).map_err(|_| Fault::Damaged)?,
            pack: Code::parse(&rule.pack).map_err(|_| Fault::Damaged)?,
            outlet_id: None,
            shop_id: None,
        });
        kit_events::write(tx, &uuid(id), &event).await?;
    }
    Ok(())
}

impl RiskModule {
    /// The runs that are due, one period after the other.
    pub(crate) async fn monitor(&self, ctx: &mut Context) -> Result<(), Fault> {
        // Without rules in force nothing counts as examined.
        let Some(set) = self.in_force() else {
            return Ok(());
        };
        for grain in [Grain::Hourly, Grain::Daily] {
            for _ in 0..self.ports.settings().upkeep_batch {
                if !self.period(ctx, &set, grain).await? {
                    break;
                }
            }
        }
        Ok(())
    }

    /// One batch of one period; `false` where nothing is due.
    async fn period(
        &self,
        ctx: &mut Context,
        set: &Arc<InForce>,
        grain: Grain,
    ) -> Result<bool, Fault> {
        let settings = self.ports.settings();
        let (settings, set) = (&*settings, &**set);
        self.boundaries.step_boundary(Boundary::new(
            "risk.monitor",
            "period 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("risk.Monitor"), |tx| {
            Box::pin(async move {
                let key = [format!("monitor:{}", grain.word())];
                tx.optional::<LockSubjects>((&key,)).await?;
                let Some(end) = next(tx, settings, grain).await? else {
                    return Ok::<_, Fault>(false);
                };
                let to = instant(end)?;
                let most = i64::from(settings.upkeep_batch);
                let claimed = match grain {
                    Grain::Hourly => tx.all::<ClaimHourly>((to, most)).await?,
                    Grain::Daily => tx.all::<ClaimDaily>((to, most)).await?,
                };
                let count = i64::try_from(claimed.len()).map_err(|_| Fault::Damaged)?;
                let mut subjects: Vec<String> = claimed
                    .into_iter()
                    .flat_map(|(a, b)| [a, b])
                    .flatten()
                    .collect();
                subjects.sort_unstable();
                subjects.dedup();
                let rules: Vec<&Rule> = set
                    .rules
                    .rules
                    .iter()
                    .filter(|r| r.watches(grain, end))
                    .collect();
                let start = instant(end.saturating_sub(grain.seconds().saturating_mul(1_000)))?;
                for (rule, subject) in matches(tx, settings, &rules, &subjects, end).await? {
                    let Some((_, kind)) = &rule.alert else {
                        continue;
                    };
                    raise(tx, settings, rule, kind, &subject, (grain, start, to)).await?;
                }
                let version = i64::from(set.rules.version);
                let done = count < most;
                tx.run::<PutRun>((grain.word(), to, version, count, done))
                    .await?;
                Ok(true)
            })
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::{Grain, end_of};

    // Verifies: RSK-080. Example: RSK-080/a.
    #[test]
    fn every_moment_belongs_to_exactly_one_period() {
        let day = 86_400_000;
        assert_eq!(end_of(day - 100, Grain::Daily, 0), day);
        assert_eq!(end_of(day, Grain::Daily, 0), 2 * day);
        assert_eq!(end_of(day - 100, Grain::Daily, 3_600), 2 * day - 3_600_000);
    }
}
