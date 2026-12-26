// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The listing (`MKT-060`, `MKT-061`), the statement of a partner (`MKT-064`) and its health
//! (`MKT-065`). The module calculates no money of its own: a statement sums whole amounts and
//! the fees that `movement` reported (`MKT-063`).

use std::collections::BTreeMap;

use kit_contract::{Admitted, Caller, PersonalText, Token, Wire};
use kit_db::Context;
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::module::read_answer;
use crate::ports::code;
use crate::queries::{Health, Listed, ListedCategories, Statement};
use crate::{
    Fault, GetHealthRequest, GetHealthResponse, GetStatementRequest, GetStatementResponse,
    ListMiniAppsRequest, ListMiniAppsResponse, MarketMiniAppEntry, MarketModule, op,
};

/// Entries of one page.
const PAGE: usize = 100;

impl MarketModule {
    /// The age by which the list of a signed-in customer is cut; an age that is not known is
    /// below every limit. Without a sign-in the public index shows every live mini app with its
    /// age limit.
    async fn listing_age(
        &self,
        admitted: &Admitted<op::ListMiniApps>,
    ) -> Result<Option<i64>, Fault> {
        let session = admitted.evidence().session();
        let person = session.filter(|_| admitted.principal().caller() == Caller::Customer);
        let Some(person) = person.map(kit_contract::Session::party) else {
            return Ok(None);
        };
        self.boundaries.step_boundary(Boundary::new(
            "market.ListMiniApps",
            "age",
            Moment::BeforeSending,
        ));
        Ok(Some(self.outside.age(person).await?.map_or(0, i64::from)))
    }

    /// The name under "offered by"; a partner whose name is not known is not listed.
    async fn offered_by(
        &self,
        names: &mut BTreeMap<String, Option<PersonalText>>,
        party: &str,
    ) -> Result<Option<PersonalText>, Fault> {
        if let Some(name) = names.get(party) {
            return Ok(name.clone());
        }
        let id = PartyId::parse(party).map_err(|_| Fault::Damaged("party"))?;
        self.boundaries.step_boundary(Boundary::new(
            "market.ListMiniApps",
            "name",
            Moment::BeforeSending,
        ));
        let name = self.outside.registered_name(id).await?;
        names.insert(party.to_owned(), name.clone());
        Ok(name)
    }

    /// Live mini apps of active partners, in the order of their IDs: no place is paid.
    pub(crate) async fn listing(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListMiniApps>,
        request: &ListMiniAppsRequest,
    ) -> Result<ListMiniAppsResponse, Fault> {
        let age = self.listing_age(admitted).await?;
        let category = request.category.as_ref().map(|c| c.as_str().to_owned());
        let after = request.page_token.as_ref().map(|t| t.as_str().to_owned());
        let limit = i64::try_from(PAGE).map_err(|_| Fault::Damaged("page"))?;
        let (rows, categories) = ctx
            .read_boxed(|rx| {
                let (category, after) = (category.as_deref(), after.as_deref());
                Box::pin(async move {
                    let rows = rx.all::<Listed>((category, age, after, limit)).await?;
                    let categories = rx.all::<ListedCategories>((age,)).await?;
                    Ok::<_, kit_db::DbError>((rows, categories))
                })
            })
            .await?;
        let next = rows.last().filter(|_| rows.len() == PAGE);
        let next = next.map(|row| Token::parse(&row.0));
        let next = next.transpose().map_err(|_| Fault::Damaged("page"))?;
        let search = request.search.as_ref().map(Wire::write);
        let search = search.as_ref().and_then(|text| text.as_str());
        let search = search.map(str::to_lowercase);
        let mut names = BTreeMap::new();
        let mut mini_apps = Vec::new();
        for (_, party, entry) in rows {
            let Some(name) = self.offered_by(&mut names, &party).await? else {
                continue;
            };
            let shown = name.write();
            let shown = shown.as_str().unwrap_or_default().to_lowercase();
            if search
                .as_ref()
                .is_some_and(|wanted| !shown.contains(wanted))
            {
                continue;
            }
            let mut entry: MarketMiniAppEntry = read_answer(&entry)?;
            entry.partner_name = name;
            mini_apps.push(entry);
        }
        Ok(ListMiniAppsResponse {
            mini_apps,
            next_page_token: next,
            as_of: self.clock.now(),
            categories: categories.iter().filter_map(|row| code(&row.0)).collect(),
        })
    }

    pub(crate) async fn statement(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetStatement>,
        request: &GetStatementRequest,
    ) -> Result<GetStatementResponse, Fault> {
        let partner = request.partner_id.to_string();
        self.may_read(ctx, admitted, &partner).await?;
        let (from, to) = (request.from.to_string(), request.to.to_string());
        if from > to {
            return Err(Fault::invalid("to"));
        }
        let offset = i64::from(self.settings.utc_offset_minutes);
        let row = ctx
            .read_boxed(|rx| {
                let (partner, from, to) = (&partner, &from, &to);
                Box::pin(async move { rx.optional::<Statement>((partner, from, to, offset)).await })
            })
            .await?;
        // A partner that was never approved has no currency and nothing to state.
        read_answer(&row.ok_or(Fault::not_found())?.0)
    }

    /// The last 24 hours. A share of nothing is given as zero beside its count of zero.
    pub(crate) async fn partner_health(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetHealth>,
        request: &GetHealthRequest,
    ) -> Result<GetHealthResponse, Fault> {
        let partner = request.partner_id.to_string();
        self.may_read(ctx, admitted, &partner).await?;
        let row = ctx
            .read_boxed(|rx| {
                let partner = &partner;
                Box::pin(async move { rx.optional::<Health>((partner,)).await })
            })
            .await?;
        read_answer(&row.ok_or(Fault::not_found())?.0)
    }
}
