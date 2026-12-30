// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The listing (`MKT-060`, `MKT-061`), the statement of a partner (`MKT-064`) and its health
//! (`MKT-065`). The module calculates no money of its own: a statement sums whole amounts and
//! the fees that `movement` reported (`MKT-063`).

use std::collections::BTreeMap;

use kit_contract::{Admitted, Caller, PersonalText, Token, Wire};
use kit_db::Context;
use kit_flow::{Boundary, Moment};
use kit_ids::{MiniAppId, PartyId};

use crate::module::read_answer;
use crate::ports::code;
use crate::queries::{Health, Listed, ListedCategories, Statement};
use crate::{
    Fault, GetHealthRequest, GetHealthResponse, GetStatementRequest, GetStatementResponse,
    ListMiniAppsRequest, ListMiniAppsResponse, MarketMiniAppEntry, MarketModule, op,
};

/// Entries of one page, paid places among them.
const PAGE: usize = 100;

/// Paid, the two sort keys, the mini app, the party and the entry.
type Row = (bool, i64, i64, String, String, String);

/// Where the next page begins, and which entries the first page showed as paid.
struct Cursor {
    first: i64,
    second: i64,
    after: String,
    shown: Vec<String>,
}

impl Cursor {
    /// A token of another rule or of another form is refused. It is the caller's own: what it
    /// leaves out, only the caller does not see.
    fn read(token: &str, keys: [&str; 2]) -> Result<Self, Fault> {
        let bad = || Fault::invalid("page_token");
        let mut parts = token.split('~');
        let mut next = || parts.next().ok_or_else(bad);
        if [next()?, next()?] != keys {
            return Err(bad());
        }
        let first = next()?.parse().map_err(|_| bad())?;
        let second = next()?.parse().map_err(|_| bad())?;
        let mini_app = |text: &str| {
            let id = MiniAppId::parse(text).map_err(|_| bad())?;
            Ok::<_, Fault>(id.to_string())
        };
        let after = mini_app(next()?)?;
        let shown = parts.map(mini_app).collect::<Result<Vec<_>, _>>()?;
        if shown.len() > 3 {
            return Err(bad());
        }
        Ok(Self {
            first,
            second,
            after,
            shown,
        })
    }

    /// Behind the last of these rows, which is one that is not paid.
    fn next(rows: &[Row], before: Option<Self>) -> Option<Self> {
        let (_, first, second, after, ..) = rows.last()?;
        let shown = before.map_or_else(
            || {
                let paid = rows.iter().filter(|row| row.0);
                paid.map(|row| row.3.clone()).collect()
            },
            |cursor| cursor.shown,
        );
        Some(Self {
            first: *first,
            second: *second,
            after: after.clone(),
            shown,
        })
    }

    fn write(&self, keys: [&str; 2]) -> String {
        let mut token = format!(
            "{}~{}~{}~{}~{}",
            keys[0], keys[1], self.first, self.second, self.after
        );
        for id in &self.shown {
            token.push('~');
            token.push_str(id);
        }
        token
    }
}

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

    /// The rule in force: its two facts for the database, and the code that names it.
    fn ranking(&self) -> ([&'static str; 2], String) {
        let now = self.clock.now();
        let rules = self.settings.ranking_rules.iter();
        let rule = rules
            .filter(|rule| rule.from.unix_millis() <= now.unix_millis())
            .max_by_key(|rule| rule.from.unix_millis())
            .filter(|rule| !rule.facts.is_empty());
        let Some(rule) = rule else {
            return (["", ""], "listed".to_owned());
        };
        let mut facts = rule.facts.iter().map(|fact| fact.code());
        let keys = [facts.next().unwrap_or(""), facts.next().unwrap_or("")];
        let names: Vec<&str> = rule.facts.iter().map(|fact| fact.code()).collect();
        let since = rule.from.to_string();
        let since = since.get(..10).unwrap_or_default();
        (keys, format!("{}:{since}", names.join(".")))
    }

    /// Live mini apps of active partners in the order of the published rule, the paid places
    /// first. The database makes the mark.
    pub(crate) async fn listing(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListMiniApps>,
        request: &ListMiniAppsRequest,
    ) -> Result<ListMiniAppsResponse, Fault> {
        let age = self.listing_age(admitted).await?;
        let category = request.category.as_ref().map(|c| c.as_str().to_owned());
        let (keys, rule) = self.ranking();
        let token = request.page_token.as_ref().map(Token::as_str);
        let cursor = token.map(|token| Cursor::read(token, keys)).transpose()?;
        let limit = i64::try_from(PAGE).map_err(|_| Fault::Damaged("page"))?;
        let max = i64::from(self.settings.paid_places_max);
        let (rows, categories) = ctx
            .read_boxed(|rx| {
                let (category, cursor) = (category.as_deref(), cursor.as_ref());
                Box::pin(async move {
                    let shown: Vec<&str> = cursor
                        .map_or(&[][..], |c| c.shown.as_slice())
                        .iter()
                        .map(String::as_str)
                        .collect();
                    let values = (
                        category,
                        age,
                        keys[0],
                        keys[1],
                        cursor.map(|c| c.first),
                        cursor.map(|c| c.second),
                        cursor.map(|c| c.after.as_str()),
                        &shown[..],
                        max,
                        limit,
                    );
                    let rows = rx.all::<Listed>(values).await?;
                    let categories = rx.all::<ListedCategories>((age,)).await?;
                    Ok::<_, kit_db::DbError>((rows, categories))
                })
            })
            .await?;
        let next = Cursor::next(&rows, cursor)
            .filter(|_| rows.len() == PAGE)
            .map(|cursor| Token::parse(&cursor.write(keys)))
            .transpose()
            .map_err(|_| Fault::Damaged("page"))?;
        Ok(ListMiniAppsResponse {
            mini_apps: self.entries(rows, request).await?,
            next_page_token: next,
            as_of: self.clock.now(),
            categories: categories.iter().filter_map(|row| code(&row.0)).collect(),
            ranking_rule: code(&rule).ok_or(Fault::Damaged("rule"))?,
        })
    }

    /// The entries under their names, only those that a search matches.
    async fn entries(
        &self,
        rows: Vec<Row>,
        request: &ListMiniAppsRequest,
    ) -> Result<Vec<MarketMiniAppEntry>, Fault> {
        let search = request.search.as_ref().map(Wire::write);
        let search = search.as_ref().and_then(|text| text.as_str());
        let search = search.map(str::to_lowercase);
        let mut names = BTreeMap::new();
        let mut mini_apps = Vec::new();
        for (.., party, entry) in rows {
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
        Ok(mini_apps)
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
