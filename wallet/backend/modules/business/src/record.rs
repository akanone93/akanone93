// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What administrators see: the record of actions, the sign-ins of a user and what needs
//! attention (BUS-114, BUS-116).

use kit_contract::{Admitted, Wire};
use kit_db::Context;
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;
use serde_json::{Value, json};

use crate::access::names_of;
use crate::module::{acting, is_staff, one_row, read_answer, said};
use crate::orders::parsed;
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

    /// Nothing for staff and for a user who does not administer. The most important first,
    /// each a code with its values and one action, and no score.
    pub(crate) async fn attention<O: kit_contract::Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        account: &str,
    ) -> Result<Vec<BusinessAttention>, Fault> {
        if is_staff(admitted) {
            return Ok(Vec::new());
        }
        let who = acting(admitted)?;
        let person = who.person.to_string();
        let row = ctx
            .read_boxed(|rx| {
                let params = (account, &*person);
                Box::pin(async move { rx.optional::<Attention>(params).await })
            })
            .await?;
        let text = row.ok_or(Fault::Damaged("answer"))?.0;
        let known = parsed(&text)?;
        let damaged = || Fault::Damaged("attention");
        let list = |key| known.get(key).and_then(Value::as_array).ok_or_else(damaged);
        let mut items = list("items")?.clone();
        let users = list("users")?.iter().filter_map(Value::as_str);
        let users: Vec<&str> = users.collect();
        let cutoffs = (said(&known, "week"), said(&known, "quarter"));
        items.extend(
            self.sign_in_items(who.organisation, &users, cutoffs)
                .await?,
        );
        items.sort_by_key(|item| item.get("rank").and_then(Value::as_u64));
        items
            .into_iter()
            .map(|mut item| {
                item.as_object_mut().ok_or_else(damaged)?.remove("rank");
                BusinessAttention::accept(item).map_err(|_| damaged())
            })
            .collect()
    }

    /// The two codes that need the sign-ins which `identity` knows. Where it does not answer,
    /// both are left out and the account is shown.
    async fn sign_in_items(
        &self,
        organisation: PartyId,
        users: &[&str],
        (week, quarter): (&str, &str),
    ) -> Result<Vec<Value>, Fault> {
        let (mut travelled, mut unused) = (Vec::new(), Vec::new());
        for user in users {
            let party = PartyId::parse(user).map_err(|_| Fault::Damaged("party"))?;
            self.boundaries.step_boundary(Boundary::new(
                "business.Read",
                "sign_ins",
                Moment::BeforeSending,
            ));
            let Ok(sign_ins) = self.others.sign_ins(organisation, party).await else {
                return Ok(Vec::new());
            };
            let (new, old): (Vec<_>, Vec<_>) = sign_ins
                .iter()
                .partition(|s| s.at.to_string().as_str() >= week);
            let before: Vec<_> = old.iter().filter_map(|s| s.country_code.as_ref()).collect();
            let mut recent = new.iter().filter_map(|s| s.country_code.as_ref());
            if recent.any(|country| !before.contains(&country)) {
                travelled.push(*user);
            }
            if sign_ins.iter().all(|s| s.at.to_string().as_str() < quarter) {
                unused.push(*user);
            }
        }
        let item = |rank: u64, code: &str, users: Vec<&str>, action: &str| {
            (!users.is_empty())
                .then(|| json!({ "rank": rank, "code": code, "values": users, "action": action }))
        };
        let found = [
            item(3, "signin.new_country", travelled, "business.ListSignIns"),
            item(4, "signin.unused", unused, "business.SuspendUser"),
        ];
        Ok(found.into_iter().flatten().collect())
    }
}
