// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The users of a company (BUS-003, BUS-005, BUS-006, BUS-008, BUS-009).

use kit_contract::{Admitted, Halt};
use kit_db::{Cause, Context, Tx};
use kit_flow::Boundary;
use kit_flow::Moment;
use kit_ids::{PartyId, RelationId};
use serde_json::{Value, json};

use crate::access::{Acting, Member, Touches, member_in, names_of, relation_code};
use crate::module::{account_id, acting, one_row, read_answer, said, session_party, tell};
use crate::once::Once;
use crate::queries::{Accept, GiveUp, Invitation, ListUserRows, MemberState, SuspendMember};
use crate::rights::check_rights;
use crate::{
    AcceptInvitationRequest, AcceptInvitationResponse, AddUserRequest, AddUserResponse,
    BusinessChangeState, BusinessError, BusinessEvent, BusinessGroup, BusinessModule,
    BusinessRight, BusinessUserRemoved, BusinessUserState, ChangeUserRequest, ChangeUserResponse,
    Fault, ListUsersRequest, ListUsersResponse, RemoveUserRequest, RemoveUserResponse,
    SuspendUserRequest, SuspendUserResponse, op,
};

/// What a change of a user would make of that user.
struct Proposed<'a> {
    party: PartyId,
    rights: &'a [BusinessRight],
    group: Option<BusinessGroup>,
    administer: bool,
    external: bool,
}

impl Proposed<'_> {
    fn payload(&self, invite_seconds: i64) -> Value {
        let rights: Vec<Value> = self.rights.iter().map(kit_contract::Wire::write).collect();
        json!({
            "rights": rights,
            "group": self.group.map(BusinessGroup::code),
            "administer": self.administer,
            "external": self.external,
            "invite_seconds": invite_seconds,
        })
    }
}

/// The codes of the relation that these rights need in `parties`.
pub(crate) fn codes_for(rights: &[BusinessRight], administer: bool) -> Vec<&'static str> {
    let has = |wanted: &str| {
        let actions = rights.iter().flat_map(|r| &r.actions);
        actions.map(|a| a.code()).any(|code| code == wanted)
    };
    let mut codes = vec!["view"];
    if has("create") || has("export") {
        codes.push("operate");
    }
    if has("approve") {
        codes.push("approve");
    }
    if administer {
        codes.push("manage");
    }
    codes
}

impl BusinessModule {
    pub(crate) async fn do_list_users(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListUsers>,
        request: ListUsersRequest,
    ) -> Result<ListUsersResponse, Fault> {
        let named = request.account_id.map(|id| id.to_string());
        let rights = names_of::<op::ListUsers>();
        let account = self.readable(ctx, admitted, named, &rights).await?;
        let after = request.page_token.map(|token| token.as_str().to_owned());
        let rows = ctx
            .read_boxed(|rx| {
                let params = (&*account, after.as_deref());
                Box::pin(async move { rx.all::<ListUserRows>(params).await })
            })
            .await?;
        read_answer(&one_row(rows).ok_or(Fault::Damaged("answer"))?)
    }

    pub(crate) async fn do_add_user(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AddUser>,
        request: AddUserRequest,
    ) -> Result<AddUserResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::AddUser>();
        let member = self.require_in(tx, who, &names, Touches::default()).await?;
        let proposed = Proposed {
            party: request.party_id,
            rights: &request.rights,
            group: request.group,
            administer: request.administer,
            external: request.external,
        };
        let asked = self
            .ask_user(tx, who, &member, "user_add", &proposed)
            .await?;
        let answer = AddUserResponse {
            change_id: asked.id,
            state: BusinessChangeState::Waiting,
            effective_at: asked.effective_at,
            content_hash: Some(asked.hash),
        };
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.AddUser",
            "add_user",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    pub(crate) async fn do_change_user(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ChangeUser>,
        request: ChangeUserRequest,
    ) -> Result<ChangeUserResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::ChangeUser>();
        let member = self.require_in(tx, who, &names, Touches::default()).await?;
        let proposed = Proposed {
            party: request.party_id,
            rights: &request.rights,
            group: request.group,
            administer: request.administer,
            external: request.external,
        };
        let asked = self
            .ask_user(tx, who, &member, "user_change", &proposed)
            .await?;
        let answer = ChangeUserResponse {
            change_id: asked.id,
            state: BusinessChangeState::Waiting,
            effective_at: asked.effective_at,
            content_hash: Some(asked.hash),
        };
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.ChangeUser",
            "change_user",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    async fn ask_user(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        member: &Member,
        kind: &'static str,
        proposed: &Proposed<'_>,
    ) -> Result<crate::changes::Asked, Fault> {
        if proposed.party == who.organisation {
            return Err(Fault::invalid("party_id"));
        }
        check_rights(
            member,
            proposed.rights,
            proposed.administer,
            proposed.external,
        )?;
        let invite = crate::account::seconds(self.settings.invite_lifetime)?;
        let payload = proposed.payload(invite);
        self.ask_change(tx, who, &member.account, kind, proposed.party, &payload)
            .await
    }

    pub(crate) async fn do_remove_user(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RemoveUser>,
        request: RemoveUserRequest,
    ) -> Result<RemoveUserResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let answer = if request.party_id == who.person {
            self.leave(tx, who, &request).await?
        } else {
            self.ask_removal(tx, who, request.party_id).await?
        };
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.RemoveUser",
            "remove_user",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    /// The own access is given up at once, without a second person, and needs no right but to be
    /// a user (BUS-003). The database refuses the last administrator and the last owner.
    async fn leave(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        request: &RemoveUserRequest,
    ) -> Result<RemoveUserResponse, Fault> {
        let member = member_in(tx, who, true).await?;
        // Software has no access of a person to give up (BUS-101).
        if member.technical {
            return Err(BusinessError::RightMissing.into());
        }
        let person = who.person.to_string();
        let row = tx.optional::<GiveUp>((&member.account, &person)).await?;
        match row.as_ref().map(|row| row.0.as_str()) {
            Some("OK") => {}
            Some("NOT_FOUND") => return Err(Fault::not_allowed()),
            Some("LAST_ADMINISTRATOR") => return Err(BusinessError::LastAdministrator.into()),
            _ => return Err(Fault::Damaged("outcome")),
        }
        let reason = request
            .reason_code
            .as_ref()
            .map_or("gave_up", |c| c.as_str());
        tell_removed(tx, &member.account, who.person, reason).await?;
        Ok(RemoveUserResponse {
            change_id: None,
            state: BusinessUserState::Removed,
            content_hash: None,
        })
    }

    async fn ask_removal(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        party: PartyId,
    ) -> Result<RemoveUserResponse, Fault> {
        let manage = ["company.manage"];
        let member = self
            .require_in(tx, who, &manage, Touches::default())
            .await?;
        let asked = self
            .ask_change(tx, who, &member.account, "user_remove", party, &json!({}))
            .await?;
        let target = party.to_string();
        let row = tx
            .optional::<MemberState>((&member.account, &target))
            .await?;
        let state = row.ok_or(Fault::Damaged("member"))?.0;
        let state = crate::module::accept(json!(format!(
            "BUSINESS_USER_STATE_{}",
            state.to_ascii_uppercase()
        )))?;
        Ok(RemoveUserResponse {
            change_id: Some(asked.id),
            state,
            content_hash: Some(asked.hash),
        })
    }

    pub(crate) async fn do_suspend_user(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SuspendUser>,
        request: SuspendUserRequest,
    ) -> Result<SuspendUserResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let member = member_in(tx, who, true).await?;
        let code = relation_code(&names_of::<op::SuspendUser>());
        self.others
            .check_right_in(tx, who.person, who.organisation, code)
            .await?;
        let (actor, target) = (who.person.to_string(), request.party_id.to_string());
        let params = (&*member.account, &*actor, &*target);
        let row = tx.optional::<SuspendMember>(params).await?;
        match row.as_ref().map(|row| row.0.as_str()) {
            Some("OK") => {
                let reason = request
                    .reason_code
                    .as_ref()
                    .map_or("suspended", |c| c.as_str());
                tell_removed(tx, &member.account, request.party_id, reason).await?;
            }
            Some("ALREADY") => {}
            Some("FORBIDDEN") => return Err(BusinessError::RightMissing.into()),
            Some("NOT_FOUND") => return Err(Fault::not_found()),
            Some("STATE") => return Err(Fault::changed()),
            Some("LAST_ADMINISTRATOR") => return Err(BusinessError::LastAdministrator.into()),
            _ => return Err(Fault::Damaged("outcome")),
        }
        let answer = SuspendUserResponse {
            state: BusinessUserState::Suspended,
        };
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.SuspendUser",
            "suspend_user",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    pub(crate) async fn do_accept_invitation(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AcceptInvitation>,
        request: AcceptInvitationRequest,
    ) -> Result<AcceptInvitationResponse, Halt<BusinessError>> {
        let account = request.account_id.to_string();
        self.join(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &account))
    }

    async fn join(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AcceptInvitation>,
        request: AcceptInvitationRequest,
    ) -> Result<AcceptInvitationResponse, Fault> {
        let person = session_party(admitted)?;
        let once = Once::of(admitted, &request)?;
        let account = request.account_id.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "business.AcceptInvitation",
            "check_invitation",
            Moment::BeforeChange,
        ));
        let found = ctx
            .transaction_boxed(Cause::operation("business.AcceptInvitation"), |tx| {
                let (once, account) = (&once, &account);
                Box::pin(async move { invitation(tx, once, account, person).await })
            })
            .await?;
        let (organisation, codes) = match found {
            Found::Answered(answer) => return Ok(answer),
            Found::Invited(organisation, codes) => (organisation, codes),
        };
        self.boundaries.step_boundary(Boundary::new(
            "business.AcceptInvitation",
            "add_relation",
            Moment::BeforeSending,
        ));
        let relation = self
            .others
            .add_relation(person, organisation, &codes)
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.AcceptInvitation",
            "join",
            Moment::BeforeChange,
        ));
        let joined = ctx
            .transaction_boxed(Cause::operation("business.AcceptInvitation"), |tx| {
                let (once, account) = (&once, &account);
                Box::pin(async move { joined(tx, once, account, person, relation).await })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.AcceptInvitation",
            "join",
            Moment::AfterChange,
        ));
        // A refusal is returned after the commit, which ends the relation that was made.
        joined.ok_or(BusinessError::InvitationInvalid.into())
    }
}

enum Found {
    Answered(AcceptInvitationResponse),
    Invited(PartyId, Vec<&'static str>),
}

async fn invitation(
    tx: &mut Tx<'_>,
    once: &Once,
    account: &str,
    person: PartyId,
) -> Result<Found, Fault> {
    if let Some(answer) = once.first(tx).await? {
        return Ok(Found::Answered(answer));
    }
    let party = person.to_string();
    let row = tx.optional::<Invitation>((account, &party)).await?;
    let (organisation, rights, administer) = row.ok_or(BusinessError::InvitationInvalid)?;
    let organisation = PartyId::parse(&organisation).map_err(|_| Fault::Damaged("party"))?;
    let rights: Vec<Value> = serde_json::from_str(&rights).map_err(|_| Fault::Damaged("rights"))?;
    let rights = rights
        .into_iter()
        .map(crate::module::accept::<BusinessRight>);
    let rights: Vec<BusinessRight> = rights.collect::<Result<_, _>>()?;
    Ok(Found::Invited(organisation, codes_for(&rights, administer)))
}

async fn joined(
    tx: &mut Tx<'_>,
    once: &Once,
    account: &str,
    person: PartyId,
    relation: RelationId,
) -> Result<Option<AcceptInvitationResponse>, Fault> {
    if let Some(answer) = once.first(tx).await? {
        return Ok(Some(answer));
    }
    let (party, relation) = (person.to_string(), relation.to_string());
    let row = tx.optional::<Accept>((account, &party, &relation)).await?;
    match row.as_ref().map(|row| row.0.as_str()) {
        Some("OK" | "ALREADY") => {}
        Some("INVALID") => return Ok(None),
        _ => return Err(Fault::Damaged("outcome")),
    }
    let answer = AcceptInvitationResponse {
        account_id: account_id(account)?,
        state: BusinessUserState::Active,
    };
    once.keep(tx, &answer).await?;
    Ok(Some(answer))
}

/// The event of a user whose access has ended.
pub(crate) async fn tell_removed(
    tx: &mut Tx<'_>,
    account: &str,
    party: PartyId,
    reason: &str,
) -> Result<(), Fault> {
    let reason_code =
        kit_contract::Code::parse(reason).map_err(|_| Fault::invalid("reason_code"))?;
    let event = BusinessEvent::UserRemoved(BusinessUserRemoved {
        company_id: account_id(account)?,
        party_id: party,
        reason_code,
    });
    tell(tx, account, event).await
}

/// The words of a database answer.
pub(crate) fn word(value: &Value) -> &str {
    said(value, "outcome")
}
