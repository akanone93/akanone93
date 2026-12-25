// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Seeing runs and definitions: only what the person has the rights for (RPT-026).

use kit_contract::{Admitted, Declared, Token};
use kit_db::{Context, RowId, Rx};
use kit_errors::GeneralError;

use crate::model::{code, instant, invalid, row_of, uuid_of};
use crate::queries::{self as q, Group};
use crate::rights::{PERSONAL, Person, personal_definition};
use crate::runs::{RunRow, per_currency};
use crate::{
    Definition, Fault, GetReportRequest, GetReportResponse, ListReportsRequest,
    ListReportsResponse, ReportDefinition, ReportKind, ReportModule, check, op,
};

impl ReportModule {
    pub(crate) async fn get(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::GetReport>,
        request: GetReportRequest,
    ) -> Result<GetReportResponse, Fault> {
        let person = self.person(admitted).await?;
        let id = RowId::new(request.report_id.to_bytes());
        let (run, groups) = context
            .read_boxed::<_, Fault, _>(|rx| Box::pin(async move { read_run(rx, id).await }))
            .await?;
        person.may_see(&run.spec()?, true)?;
        Ok(GetReportResponse {
            report: self.shown(&run, per_currency(groups)?)?,
        })
    }

    pub(crate) async fn list<O: Declared>(
        &self,
        context: &mut Context,
        admitted: &Admitted<O>,
        request: ListReportsRequest,
    ) -> Result<ListReportsResponse, Fault> {
        let person = self.person(admitted).await?;
        let (size, after) = page(request.page_size, request.page_token.as_ref())?;
        let rows = context
            .read_boxed::<_, Fault, _>(|rx| {
                Box::pin(async move {
                    let limit = i64::from(size).saturating_add(1);
                    Ok(rx.all::<q::ListRuns>((after, limit)).await?)
                })
            })
            .await?;
        let mut runs = Vec::new();
        for (json,) in &rows {
            runs.push(RunRow::read(json)?);
        }
        let more = runs.len() > usize::try_from(size).unwrap_or(usize::MAX);
        runs.truncate(usize::try_from(size).unwrap_or(usize::MAX));
        let next = runs.last().filter(|_| more).map(|run| token(&run.id));
        let mut reports = Vec::new();
        for run in &runs {
            if person.may_see(&run.spec()?, false).is_ok() {
                reports.push(self.shown(run, Vec::new())?);
            }
        }
        Ok(ListReportsResponse {
            definitions: self.visible(&person)?,
            reports,
            next_page_token: next.transpose()?,
            as_of: instant(self.now())?,
        })
    }

    fn visible(&self, person: &Person) -> Result<Vec<ReportDefinition>, Fault> {
        let settings = self.settings();
        let may = |d: &&Definition| {
            let personal_fits = !personal_definition(d) || person.holds(PERSONAL);
            d.kind != ReportKind::Suspicious
                && check(d).is_ok()
                && person.reads(d.class.code(), &d.area)
                && personal_fits
        };
        let shown = |d: &Definition| {
            Ok(ReportDefinition {
                code: code(&d.code)?,
                version: d.version,
                data_set: code(&d.data_set)?,
                kind: d.kind,
                class: d.class,
                period: d.period,
                formats: d.formats.clone(),
            })
        };
        let visible = settings.definitions.iter().filter(may).take(200);
        visible.map(shown).collect()
    }
}

async fn read_run(rx: &mut Rx<'_>, id: RowId) -> Result<(RunRow, Vec<Group>), Fault> {
    let row = rx.optional::<q::GetRun>((id,)).await?;
    let (json,) = row.ok_or(Fault::General(GeneralError::NotFound))?;
    let run = RunRow::read(&json)?;
    let groups = if run.sha256.is_some() {
        rx.all::<q::LineTotals>((id,)).await?
    } else {
        Vec::new()
    };
    Ok((run, groups))
}

/// The size of a page and the row after which it begins.
pub(crate) fn page(
    size: Option<u32>,
    after: Option<&Token>,
) -> Result<(u32, Option<RowId>), Fault> {
    let size = size.unwrap_or(20);
    if !(1..=100).contains(&size) {
        return Err(invalid("page_size"));
    }
    let after = after
        .map(|token| {
            let row = row_of(token.as_str()).map_err(|_| invalid("page_token"))?;
            if uuid_of(row) == token.as_str() {
                Ok(row)
            } else {
                Err(invalid("page_token"))
            }
        })
        .transpose()?;
    Ok((size, after))
}

pub(crate) fn token(id: &str) -> Result<Token, Fault> {
    Token::parse(id).map_err(|_| Fault::Damaged("token"))
}
