// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `lending.GetApplication` and `lending.ListApplications`.

use kit_contract::{Caller, Principal, Token};
use kit_db::Context;
use kit_ids::Instant;

use crate::access::Wish;
use crate::fault::Fault;
use crate::queries::ListApplicationsOf;
use crate::row::Row;
use crate::{
    GetApplicationRequest, GetApplicationResponse, LendingApplicationEntry, LendingModule,
    ListApplicationsRequest, ListApplicationsResponse,
};

/// Entries of a page where the request names none, and the most it can name.
const PAGE: u32 = 50;
const MOST: u32 = 100;

fn entry(row: &Row) -> Result<LendingApplicationEntry, Fault> {
    let code = kit_contract::Code::parse(&row.product_code);
    Ok(LendingApplicationEntry {
        id: row.id()?,
        product_code: code.map_err(|_| Fault::Damaged)?,
        state: row.state()?,
        expires_at: row.expires()?,
    })
}

impl LendingModule {
    /// Staff with the permission see every application, a person only the own ones.
    pub(crate) async fn application(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        request: &GetApplicationRequest,
        now: Instant,
    ) -> Result<GetApplicationResponse, Fault> {
        let id = request.application_id;
        let row = if principal.caller() == Caller::Staff {
            self.load(ctx, id).await?
        } else {
            self.mine(ctx, principal, id, Wish::Read).await?.1
        };
        let offer = self.offer_of(ctx, &row.id).await?;
        // The inputs of a decision are for staff only.
        let inputs = if principal.caller() == Caller::Staff {
            self.inputs_of(ctx, &row.id).await?
        } else {
            Vec::new()
        };
        Ok(GetApplicationResponse {
            application: row.shown()?,
            offer,
            inputs,
            as_of: now,
        })
    }

    /// The list holds no answers, documents or income.
    pub(crate) async fn applications(
        &self,
        ctx: &mut Context,
        request: &ListApplicationsRequest,
        now: Instant,
    ) -> Result<ListApplicationsResponse, Fault> {
        let size = request.page_size.unwrap_or(PAGE).clamp(1, MOST);
        let state = request.state.map_or("", |s| s.code()).to_owned();
        let product = request.product_code.as_ref().map_or("", |c| c.as_str());
        let product = product.to_owned();
        let before = request.expires_before.map(|i| i.to_string());
        let before = before.unwrap_or_default();
        let after = request
            .page_token
            .as_ref()
            .map_or("", Token::as_str)
            .to_owned();
        let limit = i64::from(size).saturating_add(1);
        let mut found = ctx
            .read_boxed(|rx| {
                let (state, product) = (state.clone(), product.clone());
                let (before, after) = (before.clone(), after.clone());
                Box::pin(async move {
                    let params = (&*state, &*product, &*before, &*after, limit);
                    Ok::<_, Fault>(rx.all::<ListApplicationsOf>(params).await?)
                })
            })
            .await?;
        let size = usize::try_from(size).map_err(|_| Fault::Damaged)?;
        let more = found.len() > size;
        found.truncate(size);
        let entries = found
            .iter()
            .map(|(text, lapsed)| entry(&Row::read(text, *lapsed)?))
            .collect::<Result<Vec<_>, Fault>>()?;
        let next = entries.last().filter(|_| more);
        let next = next.map(|last| Token::parse(&last.id.to_string()));
        Ok(ListApplicationsResponse {
            next_page_token: next.transpose().map_err(|_| Fault::Damaged)?,
            entries,
            as_of: now,
        })
    }
}
