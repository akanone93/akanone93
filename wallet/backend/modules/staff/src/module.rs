// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations. One that is not built yet answers `FeatureDisabled`: its line leaves
//! the list when its function is written.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the unbuilt operations await nothing"
)]

use kit_contract::{Admitted, DbStore, Refusal, Store};
use kit_db::Context;
use kit_errors::GeneralError;

use crate::{
    ActivatePersonRequest, ActivatePersonResponse, AddKeyRequest, AddKeyResponse,
    ApproveEmergencyRequest, ApproveEmergencyResponse, AssignRoleRequest, AssignRoleResponse,
    BeginSignInRequest, BeginSignInResponse, CheckEmergencyRequest, CheckEmergencyResponse,
    DecideReviewRequest, DecideReviewResponse, EndAssignmentRequest, EndAssignmentResponse,
    EndKeyRequest, EndKeyResponse, EndPersonRequest, EndPersonResponse, EndSessionRequest,
    EndSessionResponse, FinishSignInRequest, FinishSignInResponse, GetChangeRequest,
    GetChangeResponse, GetListsRequest, GetListsResponse, GetPersonRequest, GetPersonResponse,
    InvitePersonRequest, InvitePersonResponse, ListChangesRequest, ListChangesResponse,
    ListClientsRequest, ListClientsResponse, ListEmergenciesRequest, ListEmergenciesResponse,
    ListPeopleRequest, ListPeopleResponse, ListReviewsRequest, ListReviewsResponse,
    ListRolesRequest, ListRolesResponse, ListSessionsRequest, ListSessionsResponse,
    ObjectChangeRequest, ObjectChangeResponse, PrepareChangeRequest, PrepareChangeResponse,
    PutClientRequest, PutClientResponse, PutRoleRequest, PutRoleResponse, RenewTokenRequest,
    RenewTokenResponse, RequestEmergencyRequest, RequestEmergencyResponse, ResumePersonRequest,
    ResumePersonResponse, SignChangeRequest, SignChangeResponse, StaffApi, StaffError,
    StartDisplayRequest, StartDisplayResponse, SuspendPersonRequest, SuspendPersonResponse,
    WatchListsRequest, WatchListsResponse, WithdrawChangeRequest, WithdrawChangeResponse, op,
};

/// The module over its database.
#[derive(Debug, Default)]
pub struct StaffModule;

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<StaffError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<StaffError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl StaffApi for StaffModule {
            type Store = DbStore;

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    writes begin_sign_in(op::BeginSignIn, BeginSignInRequest) -> BeginSignInResponse;
    writes finish_sign_in(op::FinishSignIn, FinishSignInRequest) -> FinishSignInResponse;
    writes renew_token(op::RenewToken, RenewTokenRequest) -> RenewTokenResponse;
    writes end_session(op::EndSession, EndSessionRequest) -> EndSessionResponse;
    reads list_sessions(op::ListSessions, ListSessionsRequest) -> ListSessionsResponse;
    writes start_display(op::StartDisplay, StartDisplayRequest) -> StartDisplayResponse;
    reads list_people(op::ListPeople, ListPeopleRequest) -> ListPeopleResponse;
    reads get_person(op::GetPerson, GetPersonRequest) -> GetPersonResponse;
    writes invite_person(op::InvitePerson, InvitePersonRequest) -> InvitePersonResponse;
    writes activate_person(op::ActivatePerson, ActivatePersonRequest) -> ActivatePersonResponse;
    writes resume_person(op::ResumePerson, ResumePersonRequest) -> ResumePersonResponse;
    writes suspend_person(op::SuspendPerson, SuspendPersonRequest) -> SuspendPersonResponse;
    writes end_person(op::EndPerson, EndPersonRequest) -> EndPersonResponse;
    writes add_key(op::AddKey, AddKeyRequest) -> AddKeyResponse;
    writes end_key(op::EndKey, EndKeyRequest) -> EndKeyResponse;
    writes put_role(op::PutRole, PutRoleRequest) -> PutRoleResponse;
    writes assign_role(op::AssignRole, AssignRoleRequest) -> AssignRoleResponse;
    writes end_assignment(op::EndAssignment, EndAssignmentRequest) -> EndAssignmentResponse;
    writes prepare_change(op::PrepareChange, PrepareChangeRequest) -> PrepareChangeResponse;
    writes sign_change(op::SignChange, SignChangeRequest) -> SignChangeResponse;
    writes object_change(op::ObjectChange, ObjectChangeRequest) -> ObjectChangeResponse;
    writes withdraw_change(op::WithdrawChange, WithdrawChangeRequest) -> WithdrawChangeResponse;
    reads list_changes(op::ListChanges, ListChangesRequest) -> ListChangesResponse;
    reads get_change(op::GetChange, GetChangeRequest) -> GetChangeResponse;
    reads get_lists(op::GetLists, GetListsRequest) -> GetListsResponse;
    reads watch_lists(op::WatchLists, WatchListsRequest) -> WatchListsResponse;
    writes request_emergency(op::RequestEmergency, RequestEmergencyRequest) -> RequestEmergencyResponse;
    writes approve_emergency(op::ApproveEmergency, ApproveEmergencyRequest) -> ApproveEmergencyResponse;
    writes check_emergency(op::CheckEmergency, CheckEmergencyRequest) -> CheckEmergencyResponse;
    reads list_reviews(op::ListReviews, ListReviewsRequest) -> ListReviewsResponse;
    writes decide_review(op::DecideReview, DecideReviewRequest) -> DecideReviewResponse;
    writes put_client(op::PutClient, PutClientRequest) -> PutClientResponse;
    reads list_roles(op::ListRoles, ListRolesRequest) -> ListRolesResponse;
    reads list_clients(op::ListClients, ListClientsRequest) -> ListClientsResponse;
    reads list_emergencies(op::ListEmergencies, ListEmergenciesRequest) -> ListEmergenciesResponse;
}
