// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations. One that is not built yet answers `FeatureDisabled`: its line leaves
//! the list when its function is written.

use kit_flow::Boundaries;
use std::sync::Arc;

use kit_contract::{Admitted, Declared, Halt, Refusal};
use kit_db::{Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{Clock, Random, StaffId};

use crate::fault::{Fault, halt, refusal};
use crate::queries::LockPeople;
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
    ResumePersonResponse, SignChangeRequest, SignChangeResponse, StartDisplayRequest,
    StartDisplayResponse, SuspendPersonRequest, SuspendPersonResponse, WatchListsRequest,
    WatchListsResponse, WithdrawChangeRequest, WithdrawChangeResponse,
};
use crate::{
    ConfirmRelativeRequest, ConfirmRelativeResponse, DeclareRelativeRequest,
    DeclareRelativeResponse,
};
use crate::{Outside, Secrets, StaffApi, StaffError, Trust, op};

pub(crate) struct Core<O> {
    pub(crate) outside: O,
    pub(crate) secrets: Secrets,
    pub(crate) trust: Trust,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) boundaries: Boundaries,
}

/// The module over its database and the parts around it.
pub struct StaffModule<O>(pub(crate) Arc<Core<O>>);

impl<O> Clone for StaffModule<O> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<O> core::fmt::Debug for StaffModule<O> {
    fn fmt(&self, out: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        out.write_str("StaffModule(..)")
    }
}

impl<O: Outside> StaffModule<O> {
    /// The module with these parts.
    #[must_use]
    pub fn new(
        outside: O,
        secrets: Secrets,
        trust: Trust,
        (clock, random): (Arc<dyn Clock>, Arc<dyn Random>),
    ) -> Self {
        Self(Arc::new(Core {
            outside,
            secrets,
            trust,
            clock,
            random,
            boundaries: Boundaries::default(),
        }))
    }

    /// Tells this register of each step boundary from now on (`VER-050`). Call it before the
    /// module is cloned: a clone shares the register it was made with.
    pub fn watched_by(&mut self, boundaries: Boundaries) {
        if let Some(core) = Arc::get_mut(&mut self.0) {
            core.boundaries = boundaries;
        }
    }
}

/// The bytes of a UUID in its usual text form.
pub(crate) fn uuid_row(uuid: &str) -> Option<RowId> {
    let digits: String = uuid.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).ok()?;
    Some(RowId::new(number.to_be_bytes()))
}

/// The ID in a row, which the program has written itself.
pub(crate) fn id<T, E>(row: RowId, make: impl Fn([u8; 16]) -> Result<T, E>) -> Result<T, Fault> {
    make(*row.as_bytes()).map_err(|_| Fault::Damaged)
}

pub(crate) fn staff_row(staff: StaffId) -> RowId {
    RowId::new(staff.to_bytes())
}

/// The person who asks and the second who has signed, as the request layer has checked them.
pub(crate) fn asking<O: Declared>(
    admitted: &Admitted<O>,
) -> Result<(StaffId, Option<StaffId>), Fault> {
    let signed = admitted.evidence().signed();
    let signed = signed.ok_or(Fault::General(GeneralError::NotAllowed))?;
    Ok((signed.staff(), signed.second()))
}

/// The same for an operation that two persons must have signed.
pub(crate) fn two<O: Declared>(admitted: &Admitted<O>) -> Result<(StaffId, StaffId), Fault> {
    let (first, second) = asking(admitted)?;
    let second = second.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
    Ok((first, second))
}

/// State and version of a locked person.
pub(crate) type Held = (RowId, String, i64, bool);

/// Locks all persons of a request in one statement and refuses unless each of `actors` is
/// active now, whatever their tokens still say.
pub(crate) async fn standing(
    tx: &mut Tx<'_>,
    actors: &[StaffId],
    other: Option<StaffId>,
) -> Result<Vec<Held>, Fault> {
    let rows: Vec<RowId> = actors.iter().copied().chain(other).map(staff_row).collect();
    let held = tx.lock::<LockPeople>(&rows).await?;
    let active = |actor: &StaffId| {
        let row = staff_row(*actor);
        held.iter()
            .any(|(id, state, ..)| *id == row && state == "active")
    };
    if !actors.iter().all(active) {
        return Err(StaffError::PersonNotActive.into());
    }
    Ok(held)
}

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        #[expect(
            clippy::unused_async_trait_impl,
            reason = "the unbuilt operations await nothing"
        )]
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
        #[expect(
            clippy::unused_async_trait_impl,
            reason = "the unbuilt operations await nothing"
        )]
        async fn $method(
            &self,
            _: &mut <kit_contract::DbStore as kit_contract::Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<StaffError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

/// A change in the transaction of the request, with one answer for each key.
macro_rules! writes {
    ($method:ident($op:ty, $request:ty) -> $answer:ty $(, first $check:path)?) => {
        async fn $method(
            &self,
            tx: &mut <kit_contract::DbStore as kit_contract::Store>::Transaction<'_>,
            admitted: &Admitted<$op>,
            request: $request,
        ) -> Result<$answer, Refusal<StaffError>> {
            let done = async {
                let key = crate::once::Once::of(admitted, &request)?;
                if let Some(first) = self.0.first_answer(tx, &key).await? {
                    return Ok(first);
                }
                $($check(admitted, &request)?;)?
                self.0.permitted(tx, admitted).await?;
                let answer = self.0.$method(tx, admitted, &request).await?;
                self.0.keep_answer(tx, &key, &answer).await?;
                Ok::<_, Fault>(answer)
            };
            done.await.map_err(refusal)
        }
    };
}

macro_rules! own {
    ($kind:ident $method:ident($op:ty, $request:ty) -> $answer:ty, $error:ty, $map:path) => {
        async fn $method(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<$op>,
            request: $request,
        ) -> Result<$answer, $error> {
            self.0
                .clone()
                .$method(ctx, admitted, request)
                .await
                .map_err($map)
        }
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl<O: Outside + 'static> StaffApi for StaffModule<O> {
            type Store = kit_contract::DbStore;

            own!(acts begin_sign_in(op::BeginSignIn, BeginSignInRequest) -> BeginSignInResponse,
                Halt<StaffError>, halt);
            own!(acts finish_sign_in(op::FinishSignIn, FinishSignInRequest) -> FinishSignInResponse,
                Halt<StaffError>, halt);
            own!(acts renew_token(op::RenewToken, RenewTokenRequest) -> RenewTokenResponse,
                Halt<StaffError>, halt);
            own!(reads list_sessions(op::ListSessions, ListSessionsRequest) -> ListSessionsResponse,
                Refusal<StaffError>, refusal);
            own!(reads list_people(op::ListPeople, ListPeopleRequest) -> ListPeopleResponse,
                Refusal<StaffError>, refusal);
            own!(reads get_person(op::GetPerson, GetPersonRequest) -> GetPersonResponse,
                Refusal<StaffError>, refusal);
            writes!(end_session(op::EndSession, EndSessionRequest) -> EndSessionResponse);
            writes!(declare_relative(op::DeclareRelative, DeclareRelativeRequest)
                -> DeclareRelativeResponse);
            writes!(confirm_relative(op::ConfirmRelative, ConfirmRelativeRequest)
                -> ConfirmRelativeResponse);
            writes!(invite_person(op::InvitePerson, InvitePersonRequest) -> InvitePersonResponse);
            writes!(activate_person(op::ActivatePerson, ActivatePersonRequest)
                -> ActivatePersonResponse);
            writes!(resume_person(op::ResumePerson, ResumePersonRequest) -> ResumePersonResponse,
                first crate::persons::not_self);
            writes!(suspend_person(op::SuspendPerson, SuspendPersonRequest)
                -> SuspendPersonResponse);
            writes!(end_person(op::EndPerson, EndPersonRequest) -> EndPersonResponse);
            writes!(add_key(op::AddKey, AddKeyRequest) -> AddKeyResponse);
            writes!(end_key(op::EndKey, EndKeyRequest) -> EndKeyResponse);
            writes!(put_role(op::PutRole, PutRoleRequest)
                -> PutRoleResponse);
            writes!(assign_role(op::AssignRole, AssignRoleRequest)
                -> AssignRoleResponse);
            writes!(end_assignment(op::EndAssignment, EndAssignmentRequest)
                -> EndAssignmentResponse);
            writes!(prepare_change(op::PrepareChange, PrepareChangeRequest)
                -> PrepareChangeResponse);
            writes!(sign_change(op::SignChange, SignChangeRequest)
                -> SignChangeResponse);
            writes!(object_change(op::ObjectChange, ObjectChangeRequest)
                -> ObjectChangeResponse);
            writes!(withdraw_change(op::WithdrawChange, WithdrawChangeRequest)
                -> WithdrawChangeResponse);
            own!(reads list_changes(op::ListChanges, ListChangesRequest) -> ListChangesResponse,
                Refusal<StaffError>, refusal);
            own!(reads get_change(op::GetChange, GetChangeRequest) -> GetChangeResponse,
                Refusal<StaffError>, refusal);
            own!(reads get_lists(op::GetLists, GetListsRequest) -> GetListsResponse,
                Refusal<StaffError>, refusal);
            own!(reads watch_lists(op::WatchLists, WatchListsRequest) -> WatchListsResponse,
                Refusal<StaffError>, refusal);
            writes!(request_emergency(op::RequestEmergency, RequestEmergencyRequest)
                -> RequestEmergencyResponse);
            writes!(approve_emergency(op::ApproveEmergency, ApproveEmergencyRequest)
                -> ApproveEmergencyResponse);
            writes!(check_emergency(op::CheckEmergency, CheckEmergencyRequest)
                -> CheckEmergencyResponse);
            own!(reads list_reviews(op::ListReviews, ListReviewsRequest) -> ListReviewsResponse,
                Refusal<StaffError>, refusal);
            writes!(decide_review(op::DecideReview, DecideReviewRequest)
                -> DecideReviewResponse);
            writes!(put_client(op::PutClient, PutClientRequest)
                -> PutClientResponse);
            own!(reads list_roles(op::ListRoles, ListRolesRequest) -> ListRolesResponse,
                Refusal<StaffError>, refusal);
            own!(reads list_clients(op::ListClients, ListClientsRequest) -> ListClientsResponse,
                Refusal<StaffError>, refusal);
            own!(reads list_emergencies(op::ListEmergencies, ListEmergenciesRequest) -> ListEmergenciesResponse,
                Refusal<StaffError>, refusal);

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    writes start_display(op::StartDisplay, StartDisplayRequest) -> StartDisplayResponse;
}
