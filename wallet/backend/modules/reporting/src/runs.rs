// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Runs: asking for a report, seeing it and cancelling it (RPT-020 to RPT-027).

use kit_contract::{Admitted, Caller, EntityRef, Hash};
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{ReportId, ScheduleId};
use kit_money::{Currency, Money};
use serde::{Deserialize, Serialize};

use crate::model::{Once, Seen, code, date, first, instant, invalid, reveal, row_of, sha256};
use crate::queries::{self as q, Group};
use crate::rights::{FINANCE, PERSONAL, Person, personal_definition};
use crate::{
    CancelReportRequest, CancelReportResponse, DATA_SETS, DataSet, Definition, Fault, ReportError,
    ReportFormat, ReportKind, ReportModule, ReportPeriod, ReportRun, ReportState, ReportTotal,
    RequestReportRequest, RequestReportResponse, Settings, age, check, op,
};

/// What a run was asked for. It is fixed at the request.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Spec {
    pub(crate) definition_code: String,
    pub(crate) version: u32,
    pub(crate) data_set: String,
    pub(crate) period_from: String,
    pub(crate) period_to: String,
    pub(crate) format: String,
    pub(crate) columns: Vec<String>,
    pub(crate) grouping: Vec<String>,
    pub(crate) category: Option<String>,
    pub(crate) party_id: Option<String>,
    pub(crate) class: String,
    pub(crate) kind: String,
    pub(crate) area: String,
    pub(crate) personal: bool,
    pub(crate) checks: Vec<String>,
    pub(crate) xml: Option<(String, String)>,
}

/// A stored run, as the query writes it.
#[derive(Deserialize)]
pub(crate) struct RunRow {
    pub(crate) id: String,
    pub(crate) state: String,
    pub(crate) spec: String,
    pub(crate) requested_by: String,
    pub(crate) data_as_of: Option<i64>,
    pub(crate) sha256: Option<String>,
    pub(crate) rows: Option<i64>,
    pub(crate) size: Option<i64>,
    pub(crate) parts: Option<i32>,
    pub(crate) file_ref: Option<String>,
    pub(crate) expires_at: Option<i64>,
    pub(crate) supersedes: Option<String>,
    pub(crate) changed_lines: i64,
    pub(crate) reason_code: Option<String>,
    pub(crate) superseded: bool,
    pub(crate) attempts: i32,
}

impl RunRow {
    pub(crate) fn read(json: &str) -> Result<Self, Fault> {
        serde_json::from_str(json).map_err(|_| Fault::Damaged("run"))
    }

    pub(crate) fn spec(&self) -> Result<Spec, Fault> {
        serde_json::from_str(&self.spec).map_err(|_| Fault::Damaged("spec"))
    }

    pub(crate) fn report_id(&self) -> Result<ReportId, Fault> {
        let row = row_of(&self.id)?;
        ReportId::from_bytes(*row.as_bytes()).map_err(|_| Fault::Damaged("run id"))
    }
}

pub(crate) async fn load(tx: &mut Tx<'_>, id: RowId) -> Result<Option<RunRow>, Fault> {
    let row = tx.optional::<q::GetRun>((id,)).await?;
    row.map(|(json,)| RunRow::read(&json)).transpose()
}

/// The totals per currency of the lines of a run (RPT-014).
pub(crate) fn per_currency(groups: Vec<Group>) -> Result<Vec<ReportTotal>, Fault> {
    let mut sums = std::collections::BTreeMap::<String, i64>::new();
    for (_, currency, amount, _) in groups {
        if let (Some(currency), Some(amount)) = (currency, amount) {
            let sum = sums.entry(currency).or_insert(0);
            *sum = sum.checked_add(amount).ok_or(Fault::Damaged("total"))?;
        }
    }
    let total = |(currency, sum): (String, i64)| {
        let currency = Currency::parse(&currency).map_err(|_| Fault::Damaged("currency"))?;
        Ok(ReportTotal {
            column: code("amount")?,
            total: Money::new(currency, sum),
        })
    };
    sums.into_iter().map(total).collect()
}

fn state(word: &str) -> Result<ReportState, Fault> {
    Ok(match word {
        "queued" => ReportState::Queued,
        "running" => ReportState::Running,
        "ready" => ReportState::Ready,
        "blocked" => ReportState::Blocked,
        "failed" => ReportState::Failed,
        "cancelled" => ReportState::Cancelled,
        "expired" => ReportState::Expired,
        _ => return Err(Fault::Damaged("state")),
    })
}

/// The days that the lines are taken from: a state at the end of a day is never added up.
pub(crate) fn taken_from<'a>(set: &DataSet, from: &'a str, to: &'a str) -> &'a str {
    if set.stock { to } else { from }
}

pub(crate) fn data_set(code: &str) -> Result<&'static DataSet, Fault> {
    let found = DATA_SETS.iter().find(|set| set.code == code);
    found.ok_or(Fault::Damaged("data set"))
}

/// What a run shares with every newer one about the same: its report, period and form.
pub(crate) fn family_of(spec: &Spec) -> Result<Vec<u8>, Fault> {
    let family = (
        &spec.definition_code,
        &spec.period_from,
        &spec.period_to,
        &spec.format,
        &spec.category,
        &spec.party_id,
    );
    let family = serde_json::to_string(&family).map_err(|_| Fault::Damaged("spec"))?;
    Ok(sha256(family.as_bytes()))
}

impl ReportModule {
    /// The run as an answer shows it.
    pub(crate) fn shown(&self, run: &RunRow, totals: Vec<ReportTotal>) -> Result<ReportRun, Fault> {
        let spec = run.spec()?;
        let now = self.now();
        let age = run.data_as_of.map_or(0, |as_of| now.saturating_sub(as_of));
        let supersedes = run.supersedes.as_deref().map(|text| {
            let row = row_of(text)?;
            ReportId::from_bytes(*row.as_bytes()).map_err(|_| Fault::Damaged("run id"))
        });
        let requested_by = EntityRef::parse(&run.requested_by);
        Ok(ReportRun {
            id: run.report_id()?,
            definition_code: code(&spec.definition_code)?,
            definition_version: spec.version,
            state: state(&run.state)?,
            period_from: date(&spec.period_from)?,
            period_to: date(&spec.period_to)?,
            requested_by: requested_by.map_err(|_| Fault::Damaged("requester"))?,
            data_as_of: run.data_as_of.map(instant).transpose()?,
            data_age_seconds: u64::try_from(age / 1000).unwrap_or(0),
            totals,
            sha256: (run.sha256.as_deref())
                .map(|hash| Hash::parse(hash).map_err(|_| Fault::Damaged("hash")))
                .transpose()?,
            rows: u64::try_from(run.rows.unwrap_or(0)).unwrap_or(0),
            expires_at: run.expires_at.map(instant).transpose()?,
            supersedes: supersedes.transpose()?,
            changed_lines: u64::try_from(run.changed_lines).unwrap_or(0),
            reason_code: run.reason_code.as_deref().map(code).transpose()?,
        })
    }

    /// The definition of a code; a residence report that only `taxes.residenceReports`
    /// names is made here (RPT-059).
    pub(crate) fn definition(settings: &Settings, name: &str) -> Option<Definition> {
        let found = settings.definitions.iter().find(|d| d.code == name);
        if let Some(definition) = found {
            return Some(definition.clone());
        }
        settings
            .residence_reports
            .iter()
            .any(|code| code == name)
            .then(|| {
                let mut definition = Definition::standard(
                    name,
                    "tax_residence",
                    ReportPeriod::Range,
                    crate::ReportClass::Confidential,
                    "regulator",
                    ReportKind::Regulatory,
                );
                let columns = ["party_id", "category", "residence", "amount"];
                definition.columns = columns.map(str::to_owned).to_vec();
                definition.grouping.clear();
                definition
            })
    }

    /// The fixed description of a run of a definition, if the request fits it.
    pub(crate) fn spec(
        settings: &Settings,
        definition: &Definition,
        request: &RequestReportRequest,
    ) -> Result<Spec, Fault> {
        check(definition)?;
        let ruled = |code: &String| settings.rules.iter().any(|rule| &rule.code == code);
        if !definition.checks.iter().all(ruled) {
            return Err(ReportError::DefinitionInvalid.into());
        }
        if !definition.formats.contains(&request.format) {
            return Err(invalid("format"));
        }
        // The module writes `csv` and `xml`; it has no writer for the others.
        if !matches!(request.format, ReportFormat::Csv | ReportFormat::Xml) {
            return Err(GeneralError::FeatureDisabled.into());
        }
        let mut category = None;
        let mut party_id = None;
        for parameter in &request.parameters {
            let name = parameter.name.as_str();
            let slot = match name {
                "category" => &mut category,
                "party_id" => &mut party_id,
                _ => return Err(invalid("parameters")),
            };
            let allowed = definition.filters.iter().any(|filter| filter == name);
            if !allowed || slot.replace(parameter.value.as_str().to_owned()).is_some() {
                return Err(invalid("parameters"));
            }
        }
        let template = (definition.templates.iter()).find(|t| t.format == request.format);
        Ok(Spec {
            definition_code: definition.code.clone(),
            version: definition.version,
            data_set: definition.data_set.clone(),
            period_from: request.period_from.to_string(),
            period_to: request.period_to.to_string(),
            format: request.format.code().to_owned(),
            columns: definition.columns.clone(),
            grouping: definition.grouping.clone(),
            personal: personal_definition(definition) || party_id.is_some(),
            category,
            party_id,
            class: definition.class.code().to_owned(),
            kind: definition.kind.code().to_owned(),
            area: definition.area.clone(),
            checks: definition.checks.clone(),
            xml: template.map(|t| (t.root.clone(), t.row.clone())),
        })
    }

    /// The time up to which the data of the period is complete. Data that is open, old or
    /// missing is refused (RPT-005, RPT-006, RPT-010).
    pub(crate) async fn data_time(&self, tx: &mut Tx<'_>, spec: &Spec) -> Result<i64, Fault> {
        let set = data_set(&spec.data_set)?;
        let settings = self.settings();
        if set.financial {
            let from = date(&spec.period_from)?;
            let to = date(&spec.period_to)?;
            if !self.outside.books.closed(from, to).await? {
                return Err(ReportError::DayNotClosed.into());
            }
            let first_day = taken_from(set, &spec.period_from, &spec.period_to);
            let params = (set.code, first_day, &*spec.period_to);
            let filled = tx.optional::<q::FilledDays>(params).await?;
            return match filled {
                Some((Some(true), Some(as_of))) => Ok(as_of),
                _ => Err(ReportError::DataNotCurrent.into()),
            };
        }
        let as_of = tx.optional::<q::SetAsOf>((set.code,)).await?;
        let as_of = as_of.map(|(millis,)| instant(millis)).transpose()?;
        let kind = match spec.kind.as_str() {
            "management" => ReportKind::Management,
            _ => ReportKind::Regulatory,
        };
        let limit = settings.freshness.as_secs().clamp(60, 3_600);
        age(kind, as_of, instant(self.now())?, limit)?;
        let as_of = as_of.ok_or(ReportError::DataNotCurrent)?;
        Ok(as_of.unix_millis())
    }

    /// Puts a run into the queue, or finds the one that answers the same (RPT-024).
    pub(crate) async fn queue(
        &self,
        tx: &mut Tx<'_>,
        spec: &Spec,
        requested_by: &str,
    ) -> Result<RunRow, Fault> {
        let fits = tx
            .optional::<q::PeriodFits>((
                &*spec.period_from,
                &*spec.period_to,
                &*self.period_of(spec)?,
            ))
            .await?;
        if fits != Some((true,)) {
            return Err(invalid("period_to"));
        }
        let as_of = self.data_time(tx, spec).await?;
        let text = serde_json::to_string(spec).map_err(|_| Fault::Damaged("spec"))?;
        // Each requester has a run of their own, which only they cancel and are told about.
        // All schedules are one requester.
        let owner = match requested_by.split_once('_') {
            Some(("sch", _)) => "schedule",
            _ => requested_by,
        };
        let digest = sha256(format!("{owner}|{as_of}|{text}").as_bytes());
        let family = family_of(spec)?;
        let id = RowId::new(ReportId::new(self.clock(), self.random()).to_bytes());
        let params = (id, &*text, &digest, &family, requested_by, self.now());
        let id = if tx.run::<q::InsertRun>(params).await? == 1 {
            id
        } else {
            let live = tx.optional::<q::LiveRun>((&digest,)).await?;
            live.ok_or(Fault::General(GeneralError::ChangedMeanwhile))?
                .0
        };
        load(tx, id).await?.ok_or(Fault::Damaged("run"))
    }

    fn period_of(&self, spec: &Spec) -> Result<String, Fault> {
        let settings = self.settings();
        let found = Self::definition(&settings, &spec.definition_code);
        let found = found.ok_or(Fault::General(GeneralError::NotFound))?;
        Ok(found.period.code().to_owned())
    }

    /// The identity of a run that a schedule asks for.
    pub(crate) fn schedule_id(&self) -> String {
        ScheduleId::new(self.clock(), self.random()).to_string()
    }

    pub(crate) async fn request(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RequestReport>,
        request: RequestReportRequest,
    ) -> Result<RequestReportResponse, Fault> {
        let once = Once::of(admitted, &request, 0)?;
        if let Seen::Before(answer) = once.take(tx).await? {
            return first(answer);
        }
        let settings = self.settings();
        let definition = Self::definition(&settings, request.definition_code.as_str());
        let definition = definition.ok_or(Fault::General(GeneralError::NotFound))?;
        let person = match admitted.principal().caller() {
            Caller::Staff => Some(self.person(admitted).await?),
            _ => None,
        };
        // A suspicious-activity report comes from a case only (RPT-040).
        if definition.kind == ReportKind::Suspicious {
            return Err(GeneralError::NotFound.into());
        }
        let spec = Self::spec(&settings, &definition, &request)?;
        let run = match &person {
            Some(person) => {
                person.may_see(&spec, true)?;
                if definition.kind == ReportKind::Financial && !person.holds(FINANCE) {
                    return Err(ReportError::ReportNotPermitted.into());
                }
                let run = self.queue(tx, &spec, &person.staff().to_string()).await?;
                self.record_request(tx, &run, person, &spec).await?;
                run
            }
            // A module has no person who could have the right to personal columns.
            None if spec.personal => return Err(ReportError::ReportNotPermitted.into()),
            None => self.queue(tx, &spec, &self.schedule_id()).await?,
        };
        let answer = RequestReportResponse {
            report: self.shown(&run, Vec::new())?,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    /// Who asked for what, with the reason, sealed (RPT-027).
    async fn record_request(
        &self,
        tx: &mut Tx<'_>,
        run: &RunRow,
        person: &Person,
        spec: &Spec,
    ) -> Result<(), Fault> {
        if spec.personal && !person.holds(PERSONAL) {
            return Err(ReportError::ReportNotPermitted.into());
        }
        let id = row_of(&run.id)?;
        let staff = person.staff().to_string();
        let reason = (person.reason())
            .map(|reason| {
                self.outside
                    .key
                    .seal(id.as_bytes(), reveal(reason).as_bytes())
            })
            .transpose()?;
        let params = (id, &*staff, self.now(), spec.personal, reason);
        tx.run::<q::InsertRequest>(params).await?;
        Ok(())
    }

    pub(crate) async fn cancel(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CancelReport>,
        request: CancelReportRequest,
    ) -> Result<CancelReportResponse, Fault> {
        let once = Once::of(admitted, &request, 0)?;
        if let Seen::Before(answer) = once.take(tx).await? {
            return first(answer);
        }
        let id = RowId::new(request.report_id.to_bytes());
        let run = load(tx, id).await?;
        let run = run.ok_or(Fault::General(GeneralError::NotFound))?;
        // Only the requester cancels; for anybody else the run does not exist.
        let by = match admitted.principal().caller() {
            Caller::Staff => self.person(admitted).await?.staff().to_string(),
            _ if run.requested_by.starts_with("sch_") => run.requested_by.clone(),
            _ => return Err(GeneralError::NotFound.into()),
        };
        if run.requested_by != by {
            return Err(GeneralError::NotFound.into());
        }
        if tx.run::<q::CancelRun>((id, &*by)).await? != 1 {
            return Err(GeneralError::ChangedMeanwhile.into());
        }
        let run = load(tx, id).await?.ok_or(Fault::Damaged("run"))?;
        let answer = CancelReportResponse {
            report: self.shown(&run, Vec::new())?,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }
}
