// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module as [`PartyApi`]. What a later step builds answers `FeatureDisabled` and
//! changes nothing.

use core::future::{Future, ready};

use kit_contract::{Admitted, DbStore, Refusal, Refused, Store};
use kit_db::Context;
use kit_errors::{Failure, GeneralError};

use crate::lookup::Reading;
use crate::{
    AcceptRelationRequest, AcceptRelationResponse, AddContactRequest, AddContactResponse,
    AddDocumentRequest, AddDocumentResponse, AddRelationRequest, AddRelationResponse,
    CancelDeathRequest, CancelDeathResponse, CancelPhoneChangeRequest, CancelPhoneChangeResponse,
    ChangePhoneRequest, ChangePhoneResponse, CheckRightRequest, CheckRightResponse,
    ClaimNumberRequest, ClaimNumberResponse, ConfirmNumberRequest, ConfirmNumberResponse,
    CreateRequest, CreateResponse, DecideDuplicateRequest, DecideDuplicateResponse,
    DecideNumberClaimRequest, DecideNumberClaimResponse, DeletePrivateRequest,
    DeletePrivateResponse, EndRelationRequest, EndRelationResponse, EraseRequest, EraseResponse,
    ExportRequest, ExportResponse, Fault, FindByValueRequest, FindByValueResponse,
    GetExternalAccountRequest, GetExternalAccountResponse, GetHistoryRequest, GetHistoryResponse,
    GetMaskedRequest, GetMaskedResponse, GetNoteRequest, GetNoteResponse, GetRequest, GetResponse,
    ListCasesRequest, ListCasesResponse, ListRelationsRequest, ListRelationsResponse,
    MatchContactsRequest, MatchContactsResponse, MergeRequest, MergeResponse, Parties, PartyApi,
    PartyError, PartyState, PutExternalAccountRequest, PutExternalAccountResponse,
    PutNomineeRequest, PutNomineeResponse, PutNoteRequest, PutNoteResponse, ReportDeathRequest,
    ReportDeathResponse, SearchByNameRequest, SearchByNameResponse, SetIdentityNumberRequest,
    SetIdentityNumberResponse, SetLevelRequest, SetLevelResponse, SetOwnershipRequest,
    SetOwnershipResponse, SetStatusRequest, SetStatusResponse, UpdateRequest, UpdateResponse, op,
};

/// How a refusal or failure reaches the caller.
fn refusal(fault: Fault) -> Refusal<PartyError> {
    let passed: Refused = match fault {
        Fault::Refused(error) => return Refusal::Module(error),
        Fault::General(error) => error.into(),
        Fault::Database(error) => match error.general() {
            Some(general) => general.into(),
            None => Failure::internal(error).into(),
        },
        other @ Fault::Damaged(_) => Failure::internal(other).into(),
    };
    Refusal::Passed(passed)
}

/// Operations that read and are built later.
macro_rules! later_reads {
    ($($method:ident($request:ty) -> $answer:ty = $op:ident;)+) => {$(
        fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<op::$op>,
            _: $request,
        ) -> impl Future<Output = Result<$answer, Refusal<PartyError>>> + Send {
            ready(Err(Refusal::Passed(GeneralError::FeatureDisabled.into())))
        }
    )+};
}

/// Operations that write and are built later.
macro_rules! later_writes {
    ($($method:ident($request:ty) -> $answer:ty = $op:ident;)+) => {$(
        fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<op::$op>,
            _: $request,
        ) -> impl Future<Output = Result<$answer, Refusal<PartyError>>> + Send {
            ready(Err(Refusal::Passed(GeneralError::FeatureDisabled.into())))
        }
    )+};
}

impl PartyApi for Parties {
    type Store = DbStore;

    async fn get(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Get>,
        request: GetRequest,
    ) -> Result<GetResponse, Refusal<PartyError>> {
        let principal = admitted.principal();
        self.get_in(ctx, principal, &request).await.map_err(refusal)
    }

    async fn get_masked(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetMasked>,
        request: GetMaskedRequest,
    ) -> Result<GetMaskedResponse, Refusal<PartyError>> {
        let principal = admitted.principal();
        self.get_masked_in(ctx, principal, &request)
            .await
            .map_err(refusal)
    }

    async fn update(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::Update>,
        request: UpdateRequest,
    ) -> Result<UpdateResponse, Refusal<PartyError>> {
        self.update_in(tx, admitted, &request)
            .await
            .map_err(refusal)
    }

    async fn get_history(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetHistory>,
        request: GetHistoryRequest,
    ) -> Result<GetHistoryResponse, Refusal<PartyError>> {
        let principal = admitted.principal();
        self.history_in(ctx, principal, &request)
            .await
            .map_err(refusal)
    }

    async fn add_relation(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::AddRelation>,
        request: AddRelationRequest,
    ) -> Result<AddRelationResponse, Refusal<PartyError>> {
        let principal = admitted.principal();
        self.add_relation_in(tx, principal, &request)
            .await
            .map_err(refusal)
    }

    async fn accept_relation(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::AcceptRelation>,
        request: AcceptRelationRequest,
    ) -> Result<AcceptRelationResponse, Refusal<PartyError>> {
        let principal = admitted.principal();
        self.accept_relation_in(tx, principal, &request)
            .await
            .map_err(refusal)
    }

    async fn end_relation(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::EndRelation>,
        request: EndRelationRequest,
    ) -> Result<EndRelationResponse, Refusal<PartyError>> {
        let principal = admitted.principal();
        self.end_relation_in(tx, principal, &request)
            .await
            .map_err(refusal)
    }

    async fn list_relations(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListRelations>,
        request: ListRelationsRequest,
    ) -> Result<ListRelationsResponse, Refusal<PartyError>> {
        let principal = admitted.principal();
        self.list_relations_in(ctx, principal, &request)
            .await
            .map_err(refusal)
    }

    async fn add_document(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::AddDocument>,
        request: AddDocumentRequest,
    ) -> Result<AddDocumentResponse, Refusal<PartyError>> {
        let principal = admitted.principal();
        self.add_document_in(tx, principal, &request)
            .await
            .map_err(refusal)
    }

    async fn set_ownership(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SetOwnership>,
        request: SetOwnershipRequest,
    ) -> Result<SetOwnershipResponse, Refusal<PartyError>> {
        let principal = admitted.principal();
        self.set_ownership_in(tx, principal, &request)
            .await
            .map_err(refusal)
    }

    async fn put_nominee(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::PutNominee>,
        request: PutNomineeRequest,
    ) -> Result<PutNomineeResponse, Refusal<PartyError>> {
        let principal = admitted.principal();
        self.put_nominee_in(tx, principal, &request)
            .await
            .map_err(refusal)
    }

    async fn create(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        _: &Admitted<op::Create>,
        request: CreateRequest,
    ) -> Result<CreateResponse, Refusal<PartyError>> {
        self.create_in(tx, &request).await.map_err(refusal)
    }

    async fn set_identity_number(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SetIdentityNumber>,
        mut request: SetIdentityNumberRequest,
    ) -> Result<SetIdentityNumberResponse, Refusal<PartyError>> {
        request.party_id = self.survivor(tx, request.party_id).await.map_err(refusal)?;
        let actor = admitted.principal().name();
        let done = self.set_identity_number_in(tx, &actor, &request).await;
        done.map_err(refusal)
    }

    async fn add_contact(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        _: &Admitted<op::AddContact>,
        mut request: AddContactRequest,
    ) -> Result<AddContactResponse, Refusal<PartyError>> {
        request.party_id = self.survivor(tx, request.party_id).await.map_err(refusal)?;
        self.add_contact_in(tx, &request).await.map_err(refusal)
    }

    async fn set_level(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SetLevel>,
        mut request: SetLevelRequest,
    ) -> Result<SetLevelResponse, Refusal<PartyError>> {
        request.party_id = self.survivor(tx, request.party_id).await.map_err(refusal)?;
        self.set_level_in(tx, admitted, &request)
            .await
            .map_err(refusal)
    }

    async fn set_status(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SetStatus>,
        mut request: SetStatusRequest,
    ) -> Result<SetStatusResponse, Refusal<PartyError>> {
        request.party_id = self.survivor(tx, request.party_id).await.map_err(refusal)?;
        self.set_status_in(tx, admitted, &request)
            .await
            .map_err(refusal)
    }

    async fn find_by_value(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::FindByValue>,
        request: FindByValueRequest,
    ) -> Result<FindByValueResponse, Refusal<PartyError>> {
        let principal = admitted.principal();
        let name = principal.name();
        let reading = Reading {
            operation: "party.FindByValue",
            principal: &name,
            purpose: principal.purpose(),
            reason: request.reason_code.as_str(),
        };
        let matches = self.find(ctx, reading, &request).await.map_err(refusal)?;
        Ok(FindByValueResponse { matches })
    }

    async fn search_by_name(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SearchByName>,
        request: SearchByNameRequest,
    ) -> Result<SearchByNameResponse, Refusal<PartyError>> {
        let principal = admitted.principal();
        let name = principal.name();
        let reading = Reading {
            operation: "party.SearchByName",
            principal: &name,
            purpose: principal.purpose(),
            reason: request.reason_code.as_str(),
        };
        let matches = self.search(ctx, reading, &request).await.map_err(refusal)?;
        Ok(SearchByNameResponse { matches })
    }

    async fn erase(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        _: &Admitted<op::Erase>,
        mut request: EraseRequest,
    ) -> Result<EraseResponse, Refusal<PartyError>> {
        request.party_id = self.survivor(tx, request.party_id).await.map_err(refusal)?;
        self.erase_in(tx, request.party_id).await.map_err(refusal)?;
        Ok(EraseResponse {
            state: PartyState::Erased,
        })
    }

    async fn check_right(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::CheckRight>,
        request: CheckRightRequest,
    ) -> Result<CheckRightResponse, Refusal<PartyError>> {
        self.check_right_in(ctx, &request).await.map_err(refusal)
    }

    async fn change_phone(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ChangePhone>,
        mut request: ChangePhoneRequest,
    ) -> Result<ChangePhoneResponse, Refusal<PartyError>> {
        request.party_id = self.survivor(tx, request.party_id).await.map_err(refusal)?;
        self.change_phone_in(tx, admitted.principal(), &request)
            .await
            .map_err(refusal)
    }

    async fn cancel_phone_change(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::CancelPhoneChange>,
        mut request: CancelPhoneChangeRequest,
    ) -> Result<CancelPhoneChangeResponse, Refusal<PartyError>> {
        request.party_id = self.survivor(tx, request.party_id).await.map_err(refusal)?;
        self.cancel_phone_change_in(tx, admitted.principal(), &request)
            .await
            .map_err(refusal)
    }

    async fn claim_number(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ClaimNumber>,
        mut request: ClaimNumberRequest,
    ) -> Result<ClaimNumberResponse, Refusal<PartyError>> {
        request.claimant_id = self
            .survivor(tx, request.claimant_id)
            .await
            .map_err(refusal)?;
        self.claim_number_in(tx, admitted.principal(), &request)
            .await
            .map_err(refusal)
    }

    async fn confirm_number(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ConfirmNumber>,
        mut request: ConfirmNumberRequest,
    ) -> Result<ConfirmNumberResponse, Refusal<PartyError>> {
        request.holder_id = self
            .survivor(tx, request.holder_id)
            .await
            .map_err(refusal)?;
        request.claimant_id = self
            .survivor(tx, request.claimant_id)
            .await
            .map_err(refusal)?;
        self.confirm_number_in(tx, admitted.principal(), &request)
            .await
            .map_err(refusal)
    }

    async fn decide_number_claim(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::DecideNumberClaim>,
        mut request: DecideNumberClaimRequest,
    ) -> Result<DecideNumberClaimResponse, Refusal<PartyError>> {
        request.holder_id = self
            .survivor(tx, request.holder_id)
            .await
            .map_err(refusal)?;
        request.claimant_id = self
            .survivor(tx, request.claimant_id)
            .await
            .map_err(refusal)?;
        self.decide_number_claim_in(tx, admitted.principal(), &request)
            .await
            .map_err(refusal)
    }

    async fn merge(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::Merge>,
        request: MergeRequest,
    ) -> Result<MergeResponse, Refusal<PartyError>> {
        self.merge_in(tx, admitted.principal(), &request)
            .await
            .map_err(refusal)
    }

    async fn decide_duplicate(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::DecideDuplicate>,
        request: DecideDuplicateRequest,
    ) -> Result<DecideDuplicateResponse, Refusal<PartyError>> {
        self.decide_duplicate_in(tx, admitted.principal(), &request)
            .await
            .map_err(refusal)
    }

    async fn report_death(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ReportDeath>,
        request: ReportDeathRequest,
    ) -> Result<ReportDeathResponse, Refusal<PartyError>> {
        self.report_death_in(tx, admitted.principal(), &request)
            .await
            .map_err(refusal)
    }

    later_reads! {
        list_cases(ListCasesRequest) -> ListCasesResponse = ListCases;
        match_contacts(MatchContactsRequest) -> MatchContactsResponse = MatchContacts;
        export(ExportRequest) -> ExportResponse = Export;
        get_external_account(GetExternalAccountRequest) -> GetExternalAccountResponse = GetExternalAccount;
        get_note(GetNoteRequest) -> GetNoteResponse = GetNote;
    }

    later_writes! {
        cancel_death(CancelDeathRequest) -> CancelDeathResponse = CancelDeath;
        put_external_account(PutExternalAccountRequest) -> PutExternalAccountResponse = PutExternalAccount;
        put_note(PutNoteRequest) -> PutNoteResponse = PutNote;
        delete_private(DeletePrivateRequest) -> DeletePrivateResponse = DeletePrivate;
    }
}
