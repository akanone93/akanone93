// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What administrators see: the record of actions, the sign-ins of a user and what needs
//! attention (BUS-114, BUS-116).

use kit_contract::{Admitted, Wire};
use kit_db::Context;
use kit_flow::{Boundary, Moment};

use crate::access::names_of;
use crate::module::{acting, is_staff, one_row, read_answer};
use crate::queries::{Attention, AuditRows, MemberState};
use crate::{
    BusinessAttention, BusinessModule, Fault, GetAuditRequest, GetAuditResponse,
    ListSignInsRequest, ListSignInsResponse, op,
};

impl BusinessModule {
    pub(crate) async fn do_get_audit(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetAudit>,
        request: GetAuditRequest,
    ) -> Result<GetAuditResponse, Fault> {
        let asked = request.account_id.map(|id| id.to_string());
        let names = names_of::<op::GetAudit>();
        let account = self.readable(ctx, admitted, asked, &names).await?;
        let after = request.page_token.map(|token| token.as_str().to_owned());
        let rows = ctx
            .read_boxed(|rx| {
                let params = (&*account, after.as_deref());
                Box::pin(async move { rx.all::<AuditRows>(params).await })
            })
            .await?;
        let mut answer: GetAuditResponse =
            read_answer(&one_row(rows).ok_or(Fault::Damaged("answer"))?)?;
        answer.as_of = self.clock.now();
        Ok(answer)
    }

    /// Only a user of the own company; another person does not exist here.
    pub(crate) async fn do_list_sign_ins(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListSignIns>,
        request: ListSignInsRequest,
    ) -> Result<ListSignInsResponse, Fault> {
        let who = acting(admitted)?;
        let names = names_of::<op::ListSignIns>();
        let member = self.require(ctx, who, &names).await?;
        let party = request.party_id.to_string();
        let found = ctx
            .read_boxed(|rx| {
                let params = (&*member.account, &*party);
                Box::pin(async move { rx.optional::<MemberState>(params).await })
            })
            .await?;
        if found.is_none() {
            return Err(Fault::not_found());
        }
        self.boundaries.step_boundary(Boundary::new(
            "business.Read",
            "sign_ins",
            Moment::BeforeSending,
        ));
        let sign_ins = self
            .others
            .sign_ins(who.organisation, request.party_id)
            .await?;
        Ok(ListSignInsResponse {
            sign_ins,
            next_page_token: None,
            as_of: self.clock.now(),
        })
    }

    /// Nothing for staff and for a user who does not administer.
    pub(crate) async fn attention<O: kit_contract::Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        account: &str,
    ) -> Result<Vec<BusinessAttention>, Fault> {
        if is_staff(admitted) {
            return Ok(Vec::new());
        }
        let person = acting(admitted)?.person.to_string();
        let row = ctx
            .read_boxed(|rx| {
                let params = (account, &*person);
                Box::pin(async move { rx.optional::<Attention>(params).await })
            })
            .await?;
        let text = row.ok_or(Fault::Damaged("answer"))?.0;
        let list: Vec<serde_json::Value> =
            serde_json::from_str(&text).map_err(|_| Fault::Damaged("attention"))?;
        list.into_iter()
            .map(|one| BusinessAttention::accept(one).map_err(|_| Fault::Damaged("attention")))
            .collect()
    }
}
