// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Maintenance notices, what a program refuses because of them or of the state of the
//! institution, and the daily look at the calendar (CFG-094, 095, 101, 103, 104, QLT-025).

use std::sync::PoisonError;
use std::time::Duration;

use kit_contract::{Admitted, Declared};
use kit_db::{Cause, Context, Query, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ConfigVersionId, Instant};
use serde_json::Value;

use crate::life::Fault;
use crate::module::{Configuration, Stop, code, damaged, database, in_force, read};
use crate::queries::{Alert, Announce, EndNotice, Notice};
use crate::reader::Reader;
use crate::{
    ConfigCalendarMissing, ConfigError, ConfigEvent, ConfigInstitutionState as State,
    ConfigMaintenanceAnnounced, ConfigNotice, ConfigNoticeState, op,
};

/// `config.calendarWarning`.
const WARNING_DAYS: i64 = 60;

pub(crate) type NoticeRow = <Notice as Query>::Row;

/// A notice as it stands at a moment: a start that is reached makes it run, a passed end ends
/// it.
fn shown(row: &NoticeRow, now: Instant) -> Option<ConfigNotice> {
    let (id, services, starts, ends, texts, state) = row;
    let (starts_at, ends_at) = (Instant::parse(starts).ok()?, Instant::parse(ends).ok()?);
    let at = now.unix_millis();
    let state = match state.as_str() {
        "cancelled" => ConfigNoticeState::Cancelled,
        "ended" => ConfigNoticeState::Ended,
        _ if at >= ends_at.unix_millis() => ConfigNoticeState::Ended,
        _ if at >= starts_at.unix_millis() => ConfigNoticeState::Running,
        _ => ConfigNoticeState::Announced,
    };
    let codes = |all: &[String]| all.iter().map(|s| code(s).ok()).collect::<Option<Vec<_>>>();
    Some(ConfigNotice {
        id: code(id).ok()?,
        services: codes(services)?,
        starts_at,
        ends_at,
        text_keys: codes(texts)?,
        state,
    })
}

impl Reader {
    /// The notices that are announced or running.
    #[must_use]
    pub fn notices(&self, now: Instant) -> Vec<ConfigNotice> {
        let rows = self.notices.read().unwrap_or_else(PoisonError::into_inner);
        let open = |n: &ConfigNotice| {
            matches!(
                n.state,
                ConfigNoticeState::Announced | ConfigNoticeState::Running
            )
        };
        rows.iter()
            .filter_map(|row| shown(row, now))
            .filter(open)
            .collect()
    }

    /// Refuses a change of a service while a notice for it runs (CFG-104). Reading goes on.
    ///
    /// # Errors
    /// `WLT-0014` with the end.
    pub fn in_service(&self, service: &str, now: Instant) -> Result<(), GeneralError> {
        let until = self
            .notices(now)
            .into_iter()
            .filter(|n| n.state == ConfigNoticeState::Running)
            .filter(|n| n.services.is_empty() || n.services.iter().any(|s| s.as_str() == service))
            .map(|n| n.ends_at)
            .max_by_key(|end| end.unix_millis());
        let Some(until) = until else {
            return Ok(());
        };
        let left = until.unix_millis().saturating_sub(now.unix_millis());
        let after = Duration::from_millis(u64::try_from(left).unwrap_or(0));
        Err(GeneralError::Maintenance { after })
    }

    /// Refuses a function group that the state of the institution does not allow (CFG-094,
    /// 095). Viewing is always possible; with no known state nothing else is.
    ///
    /// # Errors
    /// `WLT-1561`.
    pub fn allows(&self, function: &str) -> Result<(), ConfigError> {
        let held = self
            .institution
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        let open = function == "view"
            || held.as_ref().is_some_and(|(state, suspended)| match state {
                State::Created | State::Configuring | State::Testing | State::Live => true,
                State::Suspended => !suspended.iter().any(|f| f == function),
                State::Closing => matches!(function, "withdraw" | "sign_in"),
                State::Closed => false,
            });
        if open {
            Ok(())
        } else {
            Err(ConfigError::FunctionSuspended)
        }
    }
}

/// Every language of the institution has a text key that ends in it.
fn translated(languages: &[&str], keys: &[kit_contract::Code]) -> bool {
    !languages.is_empty()
        && languages.iter().all(|language| {
            let ending = format!(".{language}");
            keys.iter().any(|k| k.as_str().ends_with(&ending))
        })
}

fn key_of<O: Declared>(admitted: &Admitted<O>) -> Result<String, Stop> {
    let scope = admitted.scope().ok_or_else(|| damaged(()))?;
    Ok(format!(
        "{} {} {}",
        scope.principal, scope.operation, scope.key
    ))
}

fn invalid(path: &str) -> Stop {
    code(path).map_or_else(
        |stop| stop,
        |path| ConfigError::DocumentInvalid { path }.into(),
    )
}

impl Configuration {
    async fn found(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        key: &str,
    ) -> Result<Option<ConfigNotice>, Stop> {
        let row = tx.optional::<Notice>((id, key)).await.map_err(database)?;
        Ok(row.and_then(|row| shown(&row, self.clock.now())))
    }

    async fn tell(&self, tx: &mut Tx<'_>, notice: &ConfigNotice) -> Result<(), Stop> {
        let event = ConfigEvent::MaintenanceAnnounced(ConfigMaintenanceAnnounced {
            notice_id: notice.id.clone(),
            services: notice.services.clone(),
            starts_at: notice.starts_at,
            ends_at: notice.ends_at,
            state: notice.state,
        });
        let subject = format!("notice:{}", self.clock.now().unix_millis());
        kit_events::write(tx, subject, &event)
            .await
            .map_err(database)?;
        Ok(())
    }

    pub(crate) async fn announce(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AnnounceMaintenance>,
        request: crate::AnnounceMaintenanceRequest,
    ) -> Result<crate::AnnounceMaintenanceResponse, Stop> {
        let by = admitted.principal().staff_id();
        let by = by.filter(|_| admitted.holds("wallet.config.maintenance"));
        let by = by.ok_or(GeneralError::NotAllowed)?.to_string();
        let key = key_of(admitted)?;
        if let Some(notice) = self.found(tx, "", &key).await? {
            return Ok(crate::AnnounceMaintenanceResponse { notice });
        }
        let (starts, ends) = (
            request.starts_at.unix_millis(),
            request.ends_at.unix_millis(),
        );
        let now = self.clock.now().unix_millis();
        if ends <= starts || ends <= now {
            return Err(invalid("ends_at"));
        }
        let documents = in_force(tx).await?;
        let languages: Vec<&str> = documents
            .iter()
            .find(|((kind, _), _)| kind == "institution")
            .and_then(|(_, d)| d.get("languages")?.as_array())
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if !translated(&languages, &request.text_keys) {
            return Err(invalid("text_keys"));
        }
        let id = ConfigVersionId::new(self.clock.as_ref(), self.random.as_ref()).to_string();
        let words = |all: &[kit_contract::Code]| {
            all.iter()
                .map(|c| c.as_str().to_owned())
                .collect::<Vec<_>>()
        };
        let (services, texts) = (words(&request.services), words(&request.text_keys));
        let state = if starts <= now {
            "running"
        } else {
            "announced"
        };
        let (from, to) = (request.starts_at.to_string(), request.ends_at.to_string());
        let reason = read(&request.reason);
        let params = (
            &*id, &*services, &*from, &*to, &*texts, state, &*by, reason, &*key,
        );
        tx.run::<Announce>(params).await.map_err(database)?;
        let notice = self.found(tx, &id, "").await?.ok_or_else(|| damaged(()))?;
        self.tell(tx, &notice).await?;
        Ok(crate::AnnounceMaintenanceResponse { notice })
    }

    /// Withdraws a notice before its start, or ends a running one.
    pub(crate) async fn end(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::EndMaintenance>,
        request: crate::EndMaintenanceRequest,
    ) -> Result<crate::EndMaintenanceResponse, Stop> {
        let by = admitted.principal().staff_id();
        let by = by.filter(|_| admitted.holds("wallet.config.maintenance"));
        let by = by.ok_or(GeneralError::NotAllowed)?.to_string();
        let id = request.notice_id.as_str();
        let notice = self
            .found(tx, id, "")
            .await?
            .ok_or(GeneralError::NotFound)?;
        let to = match notice.state {
            ConfigNoticeState::Announced => "cancelled",
            ConfigNoticeState::Running => "ended",
            ConfigNoticeState::Ended | ConfigNoticeState::Cancelled => {
                return Ok(crate::EndMaintenanceResponse { notice });
            }
        };
        let params = (id, to, &*by, read(&request.reason));
        tx.optional::<EndNotice>(params)
            .await
            .map_err(database)?
            .ok_or(GeneralError::ChangedMeanwhile)?;
        let notice = self.found(tx, id, "").await?.ok_or_else(|| damaged(()))?;
        self.tell(tx, &notice).await?;
        Ok(crate::EndMaintenanceResponse { notice })
    }

    /// Publishes `config.calendarMissing` once a day while the next year has no holidays and
    /// starts within the warning time. A program calls it every hour.
    ///
    /// # Errors
    /// The database.
    pub async fn check_calendar(&self, ctx: &mut Context) -> Result<bool, Stop> {
        let today = self.today();
        let date: jiff::civil::Date = today.parse().map_err(damaged)?;
        let later = jiff::Span::new().days(WARNING_DAYS);
        let later = date.checked_add(later).map_err(damaged)?;
        if later.year() == date.year() {
            return Ok(false);
        }
        let year = u32::try_from(later.year()).map_err(damaged)?;
        let boundary = Boundary::new("config.CheckCalendar", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let done: Result<bool, Fault> = ctx
            .transaction_boxed(Cause::operation("config.Validate"), move |tx| {
                let today = today.clone();
                Box::pin(async move {
                    let documents = in_force(tx).await?;
                    let next = format!("{year}-");
                    let entered = documents
                        .iter()
                        .filter(|((kind, _), _)| kind == "calendar")
                        .filter_map(|(_, d)| d.get("holidays")?.as_array())
                        .flatten()
                        .filter_map(|h| h.get("date")?.as_str())
                        .any(|d| d.starts_with(&next));
                    if entered || tx.optional::<Alert>(("calendar", &today)).await?.is_none() {
                        return Ok(false);
                    }
                    let event = ConfigEvent::CalendarMissing(ConfigCalendarMissing { year });
                    kit_events::write(tx, today.clone(), &event).await?;
                    Ok(true)
                })
            })
            .await;
        match done {
            Ok(told) => Ok(told),
            Err(Fault::Stopped(stop)) => Err(stop),
            Err(Fault::Database(error)) => Err(database(error)),
        }
    }
}
