// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The company account (BUS-001, BUS-007) and what staff do with it.

use kit_contract::{Admitted, Approval, Halt};
use kit_db::{Cause, Context, Tx};
use kit_flow::Boundary;
use kit_flow::Moment;
use serde_json::{Value, json};

use crate::module::{
    accept, account_id, acting, is_staff, one_row, one_staff, read_answer, said, tell, two_staff,
};
use crate::once::Once;
use crate::queries::{GetAccountRecord, ListAccountRows, ResetAdmin, SetStatus};
use crate::{
    BusinessAccountDecision, BusinessAccountState, BusinessError, BusinessEvent, BusinessMode,
    BusinessModule, BusinessUserInvited, BusinessUserState, Fault, GetAccountRequest,
    GetAccountResponse, ListAccountsRequest, ListAccountsResponse, ResetAdministratorRequest,
    ResetAdministratorResponse, SetAccountStatusRequest, SetAccountStatusResponse, op,
};

impl BusinessModule {
    /// The account that the request may read: staff name it; a user reads the company of the
    /// session, and another one does not exist for them.
    pub(crate) async fn readable<O: kit_contract::Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        named: Option<String>,
        wanted: &[&str],
    ) -> Result<String, Fault> {
        if is_staff(admitted) {
            return named.ok_or(Fault::invalid("account_id"));
        }
        let member = self.require(ctx, acting(admitted)?, wanted).await?;
        match named {
            Some(other) if other != member.account => Err(Fault::not_found()),
            _ => Ok(member.account),
        }
    }

    pub(crate) async fn do_get_account(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetAccount>,
        request: GetAccountRequest,
    ) -> Result<GetAccountResponse, Fault> {
        let named = request.account_id.map(|id| id.to_string());
        let rights = crate::access::names_of::<op::GetAccount>();
        let account = self.readable(ctx, admitted, named, &rights).await?;
        let row = ctx
            .read_boxed(|rx| {
                let account = &account;
                Box::pin(async move { rx.optional::<GetAccountRecord>((account,)).await })
            })
            .await?;
        let mut answer: GetAccountResponse = read_answer(&row.ok_or(Fault::not_found())?.0)?;
        answer.attention = self.attention(ctx, admitted, &account).await?;
        Ok(answer)
    }

    pub(crate) async fn do_list_accounts(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListAccounts>,
        request: ListAccountsRequest,
    ) -> Result<ListAccountsResponse, Fault> {
        let state = request.state.map(BusinessAccountState::code);
        let mode = request.mode.map(BusinessMode::code);
        let region = request.region_code.map(|code| code.as_str().to_owned());
        let after = request.page_token.map(|token| token.as_str().to_owned());
        let rows = ctx
            .read_boxed(|rx| {
                let params = (state, mode, region.as_deref(), after.as_deref());
                Box::pin(async move { rx.all::<ListAccountRows>(params).await })
            })
            .await?;
        read_answer(&one_row(rows).ok_or(Fault::Damaged("answer"))?)
    }

    pub(crate) async fn do_set_account_status(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetAccountStatus>,
        request: SetAccountStatusRequest,
    ) -> Result<SetAccountStatusResponse, Fault> {
        let suspend = request.decision == BusinessAccountDecision::Suspend;
        let (first, second) = if suspend {
            (one_staff(admitted)?, None)
        } else {
            admitted
                .demand(&[Approval::FourEyes, Approval::Reason])
                .map_err(Fault::General)?;
            let (first, second) = two_staff(admitted)?;
            (first, Some(second))
        };
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let account = request.account_id.to_string();
        let params = (&*account, suspend, &*first, second.as_deref());
        let row = tx.optional::<SetStatus>(params).await?;
        let state = match row.as_ref().map(|row| row.0.as_str()) {
            Some("suspended") => BusinessAccountState::Suspended,
            Some("active") => BusinessAccountState::Active,
            Some("NOT_FOUND") => return Err(Fault::not_found()),
            Some("STATE") => return Err(Fault::changed()),
            _ => return Err(Fault::Damaged("status")),
        };
        let answer = SetAccountStatusResponse { state };
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.SetAccountStatus",
            "set_status",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    pub(crate) async fn do_reset_administrator(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ResetAdministrator>,
        request: ResetAdministratorRequest,
    ) -> Result<ResetAdministratorResponse, Halt<BusinessError>> {
        let account = request.account_id.to_string();
        self.reset(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &account))
    }

    async fn reset(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ResetAdministrator>,
        request: ResetAdministratorRequest,
    ) -> Result<ResetAdministratorResponse, Fault> {
        let staff = two_staff(admitted)?;
        let once = Once::of(admitted, &request)?;
        self.boundaries.step_boundary(Boundary::new(
            "business.ResetAdministrator",
            "reset_administrator",
            Moment::BeforeChange,
        ));
        let answer = ctx
            .transaction_boxed(Cause::operation("business.ResetAdministrator"), |tx| {
                let (once, staff, request) = (&once, &staff, &request);
                Box::pin(async move { self.reset_in(tx, once, staff, request).await })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.ResetAdministrator",
            "reset_administrator",
            Moment::AfterChange,
        ));
        Ok(answer)
    }

    async fn reset_in(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        (first, second): &(String, String),
        request: &ResetAdministratorRequest,
    ) -> Result<ResetAdministratorResponse, Fault> {
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let account = request.account_id.to_string();
        let person = request.party_id.to_string();
        let seconds = seconds(self.settings.invite_lifetime)?;
        let single = request.single_owner;
        let params = (&*account, &*person, &**first, &**second, single, seconds);
        let row = tx.optional::<ResetAdmin>(params).await?;
        let text = row.ok_or(Fault::Damaged("answer"))?.0;
        let told: Value = serde_json::from_str(&text).map_err(|_| Fault::Damaged("answer"))?;
        match said(&told, "outcome") {
            "OK" => {}
            "NOT_FOUND" => return Err(Fault::not_found()),
            "EXTERNAL" => return Err(BusinessError::ExternalUserLimited.into()),
            "TEAM" => return Err(Fault::invalid("single_owner")),
            _ => return Err(Fault::Damaged("outcome")),
        }
        let state: BusinessUserState = accept(json!(format!(
            "BUSINESS_USER_STATE_{}",
            said(&told, "state").to_ascii_uppercase()
        )))?;
        let mode: BusinessMode = accept(json!(format!(
            "BUSINESS_MODE_{}",
            said(&told, "mode").to_ascii_uppercase()
        )))?;
        if state == BusinessUserState::Invited {
            let event = BusinessEvent::UserInvited(BusinessUserInvited {
                company_id: account_id(&account)?,
                party_id: request.party_id,
            });
            tell(tx, &account, event).await?;
        }
        let answer = ResetAdministratorResponse { mode, state };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }
}

pub(crate) fn seconds(time: core::time::Duration) -> Result<i64, Fault> {
    i64::try_from(time.as_secs()).map_err(|_| Fault::Damaged("setting"))
}
