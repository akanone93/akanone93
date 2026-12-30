// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations. One that is not built yet answers `FeatureDisabled`.

use core::future::Future;
use core::time::Duration;
use std::sync::Arc;

use kit_contract::shared::closure::{self, ClosureParticipant};
use kit_contract::{Admitted, Caller, DbStore, Halt, NoError, Principal, Refusal, Store};
use kit_db::{Context, RowId};
use kit_errors::{GeneralError, RecordId, ToRead, UnknownCode, Unresolved};
use kit_flow::Boundaries;
use kit_ids::{PartyId, Random};
use tokio::time::timeout;

use crate::fault::Fault;
use crate::ports::Ports;
use crate::secrets::Keys;
use crate::{
    AddToReportRequest, AddToReportResponse, AnswerInvitationRequest, AnswerInvitationResponse,
    AnswerWarningRequest, AnswerWarningResponse, CreateStopCodeRequest, CreateStopCodeResponse,
    EndFraudNoticeRequest, EndFraudNoticeResponse, EndStopCodeRequest, EndStopCodeResponse,
    GetEmergencyStopRequest, GetEmergencyStopResponse, GetProtectionRequest, GetProtectionResponse,
    GetReportNoteRequest, GetReportNoteResponse, GetReportRequest, GetReportResponse,
    GetSecurityOverviewRequest, GetSecurityOverviewResponse, GetWarningReportRequest,
    GetWarningReportResponse, GetWarningRequest, GetWarningResponse, InviteTrustedPersonRequest,
    InviteTrustedPersonResponse, KeepStopRequest, KeepStopResponse, LiftEmergencyStopRequest,
    LiftEmergencyStopResponse, ListReportsRequest, ListReportsResponse, PublishFraudNoticeRequest,
    PublishFraudNoticeResponse, PutOffPointRequest, PutOffPointResponse,
    RemoveTrustedPersonRequest, RemoveTrustedPersonResponse, ReportForRequest, ReportForResponse,
    ReportFraudRequest, ReportFraudResponse, ResignRequest, ResignResponse,
    SetEmergencyStopRequest, SetEmergencyStopResponse, SetProtectionRequest, SetProtectionResponse,
    TrustApi, TrustError, TrustStopBy, WithdrawReportRequest, WithdrawReportResponse, op,
};

/// How long the module waits. The values come from the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    /// For a step of a stop and for the lift of an enforcer: after 10 s a stop is not confirmed.
    pub step: Duration,
    /// For a point of the overview (`TRS-002`).
    pub point: Duration,
    /// For every other question to a part.
    pub question: Duration,
    /// Every answer to a helper takes this long, whatever was right (`TRS-015`).
    pub helper: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            step: Duration::from_secs(10),
            point: Duration::from_millis(500),
            question: Duration::from_secs(5),
            helper: Duration::from_secs(2),
        }
    }
}

/// The module over its database.
pub struct TrustModule<P> {
    pub(crate) ports: Arc<P>,
    pub(crate) boundaries: Boundaries,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) keys: Arc<Keys>,
    pub(crate) timing: Timing,
}

impl<P: Ports> TrustModule<P> {
    /// The module with the parts it asks, its random source, its key and its waiting times.
    #[must_use]
    pub fn new(ports: Arc<P>, random: Arc<dyn Random>, keys: Keys, timing: Timing) -> Self {
        Self {
            boundaries: Boundaries::default(),
            ports,
            random,
            keys: Arc::new(keys),
            timing,
        }
    }

    /// Has the step boundaries told to this watch, as the tests that stop the program do.
    pub fn watched_by(&mut self, boundaries: Boundaries) {
        self.boundaries = boundaries;
    }

    /// The answer of another part, or nothing where none came in time.
    pub(crate) async fn ask<T>(&self, question: impl Future<Output = Option<T>>) -> Option<T> {
        timeout(self.timing.question, question).await.ok().flatten()
    }

    /// Whose protection is meant, and as what the caller acts. Somebody else's is refused as if
    /// it did not exist.
    pub(crate) async fn whose(
        &self,
        principal: &Principal,
        named: Option<PartyId>,
    ) -> Result<(PartyId, TrustStopBy), Fault> {
        let manages = |party: &str| {
            let acting = principal.acting_for();
            acting.is_some_and(|a| a.whom().as_str() == party && a.holds("manage"))
        };
        match principal.caller() {
            Caller::Staff => named
                .map(|party| (party, TrustStopBy::Staff))
                .ok_or(Fault::invalid("partyId")),
            // A company and a guardian act in their own session. The door has asked for the
            // right of the company that opens the operation (BUS-019).
            Caller::Business => {
                principal.party().ok_or_else(Fault::not_found)?;
                let acting = principal.acting_for();
                let company = acting.and_then(|a| PartyId::parse(a.whom().as_str()).ok());
                company
                    .filter(|company| named.is_none_or(|named| named == *company))
                    .map(|company| (company, TrustStopBy::Company))
                    .ok_or(Fault::not_found())
            }
            Caller::Customer | Caller::Agent | Caller::Merchant => {
                let own = match principal.party() {
                    Some(party) => Some(party),
                    None => self.ask(self.ports.signed_by(principal)).await,
                };
                let own = own.ok_or_else(Fault::unanswered)?;
                match named {
                    Some(other) if other != own => (principal.party().is_some()
                        && manages(&other.to_string()))
                    .then_some((other, TrustStopBy::Guardian))
                    .ok_or(Fault::not_found()),
                    _ => Ok((own, TrustStopBy::Person)),
                }
            }
            _ => Err(Fault::General(GeneralError::NotAllowed)),
        }
    }
}

pub(crate) fn row(id: [u8; 16]) -> RowId {
    RowId::new(id)
}

pub(crate) fn party_of(id: RowId) -> Result<PartyId, Fault> {
    PartyId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("party"))
}

impl<P: Ports> TrustApi for TrustModule<P> {
    type Store = DbStore;

    async fn get_security_overview(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetSecurityOverview>,
        request: GetSecurityOverviewRequest,
    ) -> Result<GetSecurityOverviewResponse, Refusal<TrustError>> {
        Ok(self.overview(ctx, admitted, request).await?)
    }

    async fn put_off_point(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::PutOffPoint>,
        request: PutOffPointRequest,
    ) -> Result<PutOffPointResponse, Refusal<TrustError>> {
        Ok(self.put_off(tx, admitted, request).await?)
    }

    async fn set_emergency_stop(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetEmergencyStop>,
        request: SetEmergencyStopRequest,
    ) -> Result<SetEmergencyStopResponse, Halt<TrustError>> {
        Ok(self.set_stop(ctx, admitted, request).await?)
    }

    async fn get_emergency_stop(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetEmergencyStop>,
        request: GetEmergencyStopRequest,
    ) -> Result<GetEmergencyStopResponse, Refusal<TrustError>> {
        Ok(self.get_stop(ctx, admitted, request).await?)
    }

    async fn keep_stop(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::KeepStop>,
        request: KeepStopRequest,
    ) -> Result<KeepStopResponse, Halt<TrustError>> {
        Ok(self.keep_or_undo(ctx, admitted, request).await?)
    }

    async fn lift_emergency_stop(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::LiftEmergencyStop>,
        request: LiftEmergencyStopRequest,
    ) -> Result<LiftEmergencyStopResponse, Halt<TrustError>> {
        Ok(self.lift_stop(ctx, admitted, request).await?)
    }

    async fn create_stop_code(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CreateStopCode>,
        request: CreateStopCodeRequest,
    ) -> Result<CreateStopCodeResponse, Halt<TrustError>> {
        Ok(self.make_code(ctx, admitted, request).await?)
    }

    async fn end_stop_code(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::EndStopCode>,
        request: EndStopCodeRequest,
    ) -> Result<EndStopCodeResponse, Halt<TrustError>> {
        Ok(self.end_code(ctx, admitted, request).await?)
    }

    async fn get_protection(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetProtection>,
        request: GetProtectionRequest,
    ) -> Result<GetProtectionResponse, Refusal<TrustError>> {
        Ok(self.get_protections(ctx, admitted, request).await?)
    }

    async fn set_protection(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetProtection>,
        request: SetProtectionRequest,
    ) -> Result<SetProtectionResponse, Halt<TrustError>> {
        unsettled(self.set_choice(ctx, admitted, request).await?)
    }

    async fn invite_trusted_person(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::InviteTrustedPerson>,
        request: InviteTrustedPersonRequest,
    ) -> Result<InviteTrustedPersonResponse, Halt<TrustError>> {
        unsettled(self.invite_trusted(ctx, admitted, request).await?)
    }

    async fn remove_trusted_person(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RemoveTrustedPerson>,
        request: RemoveTrustedPersonRequest,
    ) -> Result<RemoveTrustedPersonResponse, Halt<TrustError>> {
        Ok(self.remove_trusted(ctx, admitted, request).await?)
    }

    async fn answer_invitation(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerInvitation>,
        request: AnswerInvitationRequest,
    ) -> Result<AnswerInvitationResponse, Halt<TrustError>> {
        Ok(self.answer_invite(ctx, admitted, request).await?)
    }

    async fn resign(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Resign>,
        request: ResignRequest,
    ) -> Result<ResignResponse, Halt<TrustError>> {
        Ok(self.resign_trusted(ctx, admitted, request).await?)
    }

    async fn get_warning(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetWarning>,
        request: GetWarningRequest,
    ) -> Result<GetWarningResponse, Refusal<TrustError>> {
        Ok(self.warnings_of(ctx, admitted, request).await?)
    }

    async fn answer_warning(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerWarning>,
        request: AnswerWarningRequest,
    ) -> Result<AnswerWarningResponse, Halt<TrustError>> {
        match self.answer_to(ctx, admitted, request).await? {
            (answer, None) => Ok(answer),
            (_, Some(quote)) => Err(unknown(&quote.to_string())?),
        }
    }

    async fn get_warning_report(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetWarningReport>,
        request: GetWarningReportRequest,
    ) -> Result<GetWarningReportResponse, Refusal<TrustError>> {
        Ok(self.warning_report(ctx, admitted, request).await?)
    }

    async fn get_report(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetReport>,
        request: GetReportRequest,
    ) -> Result<GetReportResponse, Refusal<TrustError>> {
        Ok(self.one_report(ctx, admitted, request).await?)
    }

    async fn get_report_note(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetReportNote>,
        request: GetReportNoteRequest,
    ) -> Result<GetReportNoteResponse, Refusal<TrustError>> {
        Ok(self.report_note(ctx, admitted, request).await?)
    }

    async fn list_reports(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListReports>,
        request: ListReportsRequest,
    ) -> Result<ListReportsResponse, Refusal<TrustError>> {
        Ok(self.reports_of(ctx, admitted, request).await?)
    }

    async fn report_fraud(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReportFraud>,
        request: ReportFraudRequest,
    ) -> Result<ReportFraudResponse, Halt<TrustError>> {
        Ok(self.report_own(ctx, admitted, request).await?)
    }

    async fn add_to_report(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AddToReport>,
        request: AddToReportRequest,
    ) -> Result<AddToReportResponse, Halt<TrustError>> {
        Ok(self.add_facts(ctx, admitted, request).await?)
    }

    async fn withdraw_report(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::WithdrawReport>,
        request: WithdrawReportRequest,
    ) -> Result<WithdrawReportResponse, Halt<TrustError>> {
        Ok(self.withdraw(ctx, admitted, request).await?)
    }

    async fn report_for(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReportFor>,
        request: ReportForRequest,
    ) -> Result<ReportForResponse, Halt<TrustError>> {
        Ok(self.report_for_caller(ctx, admitted, request).await?)
    }

    async fn publish_fraud_notice(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::PublishFraudNotice>,
        request: PublishFraudNoticeRequest,
    ) -> Result<PublishFraudNoticeResponse, Refusal<TrustError>> {
        Ok(self.publish(tx, admitted, request).await?)
    }

    async fn end_fraud_notice(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::EndFraudNotice>,
        request: EndFraudNoticeRequest,
    ) -> Result<EndFraudNoticeResponse, Refusal<TrustError>> {
        Ok(self.end_notice(tx, admitted, request).await?)
    }
}

/// Nobody knows whether `risk` has it; the record to look at.
fn unknown(record: &str) -> Result<Halt<TrustError>, Fault> {
    let read = RecordId::parse(record).ok_or(Fault::Damaged("record"))?;
    let unknown = Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, ToRead::from(read));
    Ok(Halt::Unknown(unknown))
}

/// A change that `risk` has not taken yet is unknown: it is kept and repeated.
fn unsettled<A>((answer, party): (A, Option<PartyId>)) -> Result<A, Halt<TrustError>> {
    match party {
        None => Ok(answer),
        Some(party) => Err(unknown(&party.to_string())?),
    }
}

impl<P: Ports> ClosureParticipant for TrustModule<P> {
    type Store = DbStore;

    async fn list_obligations(
        &self,
        ctx: &mut Context,
        _: &Admitted<closure::op::ListObligations>,
        request: closure::ListObligationsRequest,
    ) -> Result<closure::ListObligationsResponse, Refusal<NoError>> {
        let found = self.obligations_of(ctx, request.party_id).await;
        let obligations = found.map_err(Fault::passed)?;
        Ok(closure::ListObligationsResponse { obligations })
    }

    async fn close(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<closure::op::Close>,
        request: closure::CloseRequest,
    ) -> Result<closure::CloseResponse, Halt<NoError>> {
        let closed = self.close_party(ctx, admitted, request).await;
        closed.map_err(|fault| match fault.passed() {
            Refusal::Passed(refused) => Halt::Passed(refused),
            Refusal::Module(never) => match never {},
        })
    }
}
