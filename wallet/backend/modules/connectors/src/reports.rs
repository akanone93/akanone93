// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Conformance reports (`CNX-100`): the suite runs behind a port, and the module checks the
//! signed report itself before it stores one, whoever brings it.

use core::time::Duration;

use aws_lc_rs::signature::{ED25519, UnparsedPublicKey};
use kit_contract::{Halt, Wire};
use kit_db::{At, Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::Instant;

use crate::decode::{parsed, unbase64_bytes};
use crate::fault::{Fault, halt};
use crate::items::page;
use crate::module::ConnectorModule;
use crate::queries::{AddReport, FindRegistration, FindReport, ListReportsQuery, SameReport};
use crate::records::{row, uuid};
use crate::registry::read_json;
use crate::{
    ConnectorError, ConnectorReport, ConnectorReportResult as Outcome, ListReportsRequest,
    ListReportsResponse, StartConformanceRequest,
};

/// The longest run of the suite.
const RUN_TIME: Duration = Duration::from_mins(30);
/// How far ahead of this clock the end of a run may be.
const AHEAD_MS: i64 = 300_000;

/// The cases of §12.2, which every report must hold.
pub const REQUIRED_CASES: [&str; 49] = [
    "A1", "A2", "A3", "A4", "A5", "A6", "B1", "B2", "B3", "B4", "B5", "B6", "B7", "B8", "C1", "C2",
    "C3", "C4", "C5", "C6", "C7", "D1", "D2", "D3", "D4", "D5", "D6", "D7", "D8", "E1", "E2", "E3",
    "F1", "F2", "F3", "F4", "F5", "G1", "G2", "G3", "G4", "H1", "H2", "H3", "I1", "I2", "I3", "I4",
    "I5",
];

/// The further cases of §12.3 of these types, in the order of the catalogue of the suite.
pub fn type_cases(types: &[&str]) -> impl Iterator<Item = &'static str> {
    const OF_TYPES: [(&str, &[&str]); 3] = [
        ("payment_network", &["PN1", "PN2", "PN3", "PN4", "PN5"]),
        ("core_banking", &["CB1", "CB2", "CB3"]),
        ("message_delivery", &["MD1", "MD2", "MD3"]),
    ];
    let offered = OF_TYPES.iter().filter(|t| types.contains(&t.0));
    offered.flat_map(|t| t.1.iter().copied())
}

/// The types whose further cases the suite runs, and the one for which §12.3 names none.
const PROVABLE: [&str; 4] = [
    "payment_network",
    "core_banking",
    "message_delivery",
    "tax_documents",
];

/// Whether the suite can run every case of a type.
#[must_use]
pub fn provable(kind: &str) -> bool {
    PROVABLE.contains(&kind)
}

/// Whether a report holds every case its types demand, each once (`CNX-100`). A type whose
/// cases are not written cannot have passed them.
fn whole(report: &ConnectorReport) -> bool {
    let types: Vec<&str> = report
        .types
        .iter()
        .map(kit_contract::Code::as_str)
        .collect();
    let once = |wanted: &str| {
        let found = report.cases.iter().filter(|c| c.code.as_str() == wanted);
        found.count() == 1
    };
    let mut cases = REQUIRED_CASES.into_iter().chain(type_cases(&types));
    types.iter().all(|t| provable(t)) && cases.all(once)
}

/// Whether a text names what a suite runs against.
fn known_target(against: &str) -> bool {
    matches!(against, "simulator" | "test-system")
}

/// The bytes that the build signs over a report: each part with its length in front, so that
/// no two reports give the same bytes. The signature itself is not part of them.
#[must_use]
pub fn report_content(report: &ConnectorReport) -> Vec<u8> {
    let finished = report.finished_at.to_string();
    let counts = [report.types.len(), report.cases.len()].map(|n| n.to_string());
    let mut parts = vec![
        "connector-report-v1",
        report.id.as_str(),
        report.connector_name.as_str(),
        &counts[0],
    ];
    parts.extend(report.types.iter().map(kit_contract::Code::as_str));
    parts.extend([
        report.version.as_str(),
        report.build_id.as_str(),
        report.behaviour_hash.as_str(),
        report.suite_version.as_str(),
        report.contract_version.as_str(),
        report.against.as_str(),
        report.result.code(),
        &finished,
        &counts[1],
    ]);
    for case in &report.cases {
        parts.extend([
            case.code.as_str(),
            case.result.code(),
            case.duration.as_str(),
            case.remark.as_ref().map_or("", kit_contract::Code::as_str),
        ]);
    }
    let mut message = Vec::new();
    for part in parts {
        message.extend(u64::try_from(part.len()).unwrap_or(u64::MAX).to_be_bytes());
        message.extend(part.as_bytes());
    }
    message
}

impl ConnectorModule {
    /// Whether a report is signed by a key of the environment `test`, says `passed` only when
    /// every case did, and is neither older than `connector.reportMaxAge` nor from the future.
    pub(crate) fn proven_report(&self, report: &ConnectorReport) -> bool {
        let now = self.0.clock.now();
        let age = now
            .unix_millis()
            .saturating_sub(report.finished_at.unix_millis());
        let longest = self.ports().settings().report_max_age.as_millis();
        let fresh = i128::from(age) <= i128::try_from(longest).unwrap_or(0)
            && report.finished_at.unix_millis() <= now.unix_millis().saturating_add(AHEAD_MS);
        fresh && self.authentic_report(report)
    }

    /// [`ConnectorModule::proven_report`] without the age, which counts only when a connector
    /// becomes `active`.
    pub(crate) fn authentic_report(&self, report: &ConnectorReport) -> bool {
        let signature = unbase64_bytes(report.signature.as_str()).unwrap_or_default();
        let content = report_content(report);
        let signed = self.ports().report_keys().iter().any(|key| {
            let key = UnparsedPublicKey::new(&ED25519, key);
            key.verify(&content, &signature).is_ok()
        });
        // A case that was left out has not passed.
        let all = whole(report) && report.cases.iter().all(|c| c.result == Outcome::Passed);
        let consistent = report.result == Outcome::Failed || all;
        signed && consistent && known_target(report.against.as_str())
    }

    /// Stores a proven report once; the same ID with other content is refused.
    async fn keep_report(tx: &mut Tx<'_>, report: &ConnectorReport) -> Result<(), Fault> {
        let id = row(report.id.as_str())?;
        let text = report.write().to_string();
        let finished = At(report.finished_at);
        tx.run::<AddReport>((id, &text, finished)).await?;
        let same = tx.optional::<SameReport>((id, &text)).await?;
        if same.is_none_or(|r| !r.0) {
            return Err(ConnectorError::ReportMissing.into());
        }
        Ok(())
    }

    pub(crate) async fn imported(
        &self,
        tx: &mut Tx<'_>,
        report: ConnectorReport,
    ) -> Result<ConnectorReport, Fault> {
        if !self.proven_report(&report) {
            return Err(ConnectorError::ReportMissing.into());
        }
        Self::keep_report(tx, &report).await?;
        Ok(report)
    }

    /// Runs the suite, which only a cell of the environment `test` does, and stores its report
    /// if it is proven and about exactly the registered build.
    pub(crate) async fn conformance(
        &self,
        ctx: &mut Context,
        request: StartConformanceRequest,
    ) -> Result<ConnectorReport, Halt<ConnectorError>> {
        let connector = request.connector_id.as_str();
        let against = request.against.as_str();
        let found = ctx.read_boxed(|rx| {
            Box::pin(
                async move { Ok::<_, Fault>(rx.optional::<FindRegistration>((connector,)).await?) },
            )
        });
        let registered = found.await.map_err(halt)?;
        let (_, _, version, build, _, mut types, _) =
            registered.ok_or(ConnectorError::ConnectorUnknown)?;
        if self.ports().trust().env != proofs::Env::Test {
            return Err(ConnectorError::IllegalState.into());
        }
        if !known_target(against) {
            return Err(halt(Fault::invalid("against")));
        }
        let suite = self
            .ports()
            .suite()
            .ok_or(Fault::General(GeneralError::FeatureDisabled))
            .map_err(halt)?;
        let run = suite.run(connector.to_owned(), against.to_owned());
        let report = tokio::time::timeout(RUN_TIME, run).await.ok().flatten();
        let report = report.ok_or(ConnectorError::NoAnswer)?;
        let mut tested: Vec<String> = report.types.iter().map(|t| t.as_str().to_owned()).collect();
        tested.sort();
        types.sort();
        let about = report.version.as_str() == version
            && report.build_id.as_str() == crate::module::hex(&build)
            && report.against.as_str() == against
            && tested == types;
        if !about || !self.proven_report(&report) {
            return Err(ConnectorError::ReportMissing.into());
        }
        let boundary = Boundary::new("connector.Conformance", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.StartConformance"), |tx| {
            let report = &report;
            Box::pin(async move { Self::keep_report(tx, report).await })
        });
        done.await.map_err(halt)?;
        Ok(report)
    }

    pub(crate) async fn report(
        &self,
        ctx: &mut Context,
        report_id: &str,
    ) -> Result<ConnectorReport, Fault> {
        let id = row(report_id)?;
        let found = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.optional::<FindReport>((id,)).await?) })
        });
        let text = found.await?.and_then(|r| r.0);
        read_json(&text.ok_or(GeneralError::NotFound)?)
    }

    pub(crate) async fn reports(
        &self,
        ctx: &mut Context,
        request: &ListReportsRequest,
    ) -> Result<ListReportsResponse, Fault> {
        let size = page(request.page_size)?;
        let after = request.page_token.as_ref().map(|t| row(t.as_str()));
        let after = after.transpose()?;
        let name = request
            .connector_name
            .as_ref()
            .map(kit_contract::Code::as_str);
        let limit = i64::try_from(size.saturating_add(1)).map_err(|_| Fault::Damaged)?;
        let found = ctx.read_boxed(|rx| {
            Box::pin(async move {
                Ok::<_, Fault>(rx.all::<ListReportsQuery>((name, after, limit)).await?)
            })
        });
        let mut found = found.await?;
        let more = found.len() > size;
        found.truncate(size);
        let next = found.last().filter(|_| more).map(|r| parsed(&uuid(r.0)));
        let reports = found
            .iter()
            .map(|r| read_json(r.1.as_deref().ok_or(Fault::Damaged)?))
            .collect::<Result<_, _>>()?;
        Ok(ListReportsResponse {
            reports,
            next_page_token: next.transpose()?,
            as_of: Instant::from_unix_millis(self.0.clock.now().unix_millis())
                .map_err(|_| Fault::Damaged)?,
        })
    }
}
