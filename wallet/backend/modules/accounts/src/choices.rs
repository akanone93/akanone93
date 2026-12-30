// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The own choices of a party: names, order, hidden accounts, preferences, and the accounts
//! that the core reports.

use std::collections::{BTreeMap, BTreeSet};

use kit_contract::{Code, Masked, PersonalText};
use kit_db::{Context, Tx};
use kit_ids::PartyId;
use serde_json::{Value, json};

use crate::fault::Fault;
use crate::queries::{LinksOfParty, Preferences, SetHidden, SetNickname, SetOrder, SetPreferences};
use crate::sources::within;
use crate::store::Row;
use crate::view::{Use, code, link_in, mask, not_viewer, span};
use crate::{
    Account, AccountBankAccount, AccountModule, AccountPreferences, AccountReading,
    ListBankAccountsResponse, SetOrderRequest,
};

impl AccountModule {
    /// The account as stored, for the answer of a change.
    fn stored(&self, link: &Row) -> Result<Account, Fault> {
        let stale_after = span(self.sources.settings().bounded().stale_after);
        let now = self.clock.now().unix_millis();
        let reading = link.instant("read_at").map(|at| {
            Ok::<_, Fault>(AccountReading {
                available: link.money("available")?,
                booked: link.money("booked")?,
                as_of: Some(at),
                stale: now.saturating_sub(at.unix_millis()) > stale_after,
            })
        });
        self.account(link, reading.transpose()?)
    }

    pub(crate) async fn nickname(
        &self,
        tx: &mut Tx<'_>,
        party: &str,
        account: &str,
        nickname: Option<&PersonalText>,
    ) -> Result<Account, Fault> {
        let link = link_in(tx, account, Some(party)).await?;
        not_viewer(&link)?;
        let row = link.id("row")?;
        let sealed = match nickname {
            Some(name) => {
                let name = name.reveal_for(&Use);
                if name.chars().count() > 30 {
                    return Err(Fault::invalid("nickname"));
                }
                let place = format!("nickname:{}", link.text("row")?);
                Some(self.keys.seal(&place, name)?)
            }
            None => None,
        };
        tx.run::<SetNickname>((row, sealed.as_deref())).await?;
        self.stored(&link_in(tx, account, Some(party)).await?)
    }

    pub(crate) async fn hide(
        &self,
        tx: &mut Tx<'_>,
        party: &str,
        account: &str,
        hidden: bool,
    ) -> Result<Account, Fault> {
        let link = link_in(tx, account, Some(party)).await?;
        not_viewer(&link)?;
        tx.run::<SetHidden>((link.id("row")?, hidden)).await?;
        self.stored(&link_in(tx, account, Some(party)).await?)
    }

    pub(crate) async fn order(
        &self,
        tx: &mut Tx<'_>,
        party: &str,
        request: &SetOrderRequest,
    ) -> Result<(), Fault> {
        let links = Row::all(tx.all::<LinksOfParty>((party,)).await?)?;
        let mut rows = BTreeMap::new();
        for link in &links {
            rows.insert(link.text("id")?.to_owned(), link);
        }
        let start: Vec<String> = request
            .on_start_ids
            .iter()
            .map(ToString::to_string)
            .collect();
        if start.iter().any(|id| !rows.contains_key(id)) {
            return Err(Fault::not_found());
        }
        let mut order = Vec::new();
        let mut named = BTreeSet::new();
        for (position, id) in request.account_ids.iter().enumerate() {
            let id = id.to_string();
            if !named.insert(id.clone()) {
                return Err(Fault::invalid("account_ids"));
            }
            let link = rows.get(&id).ok_or_else(Fault::not_found)?;
            not_viewer(link)?;
            order.push(json!({"row_id": link.text("row")?, "position": position,
                "on_start": start.contains(&id)}));
        }
        let order = Value::Array(order).to_string();
        tx.run::<SetOrder>((party, &order)).await?;
        Ok(())
    }

    pub(crate) async fn preferences(
        &self,
        ctx: &mut Context,
        party: String,
    ) -> Result<AccountPreferences, Fault> {
        let rows = ctx
            .read_boxed::<_, Fault, _>(|rx| {
                let party = party.clone();
                Box::pin(async move { Ok(rx.all::<Preferences>((&party,)).await?) })
            })
            .await?;
        let Some(row) = Row::all(rows)?.into_iter().next() else {
            return Ok(AccountPreferences {
                amounts_hidden: false,
                start_sections: Vec::new(),
                quick_actions: Vec::new(),
                widget_amounts: false,
            });
        };
        let codes = |name| {
            let list = row.value(name).and_then(Value::as_array);
            let list = list.into_iter().flatten().filter_map(Value::as_str);
            list.map(code).collect::<Result<Vec<_>, _>>()
        };
        Ok(AccountPreferences {
            amounts_hidden: row.yes("hidden"),
            start_sections: codes("sections")?,
            quick_actions: codes("actions")?,
            widget_amounts: row.yes("widgets"),
        })
    }

    pub(crate) async fn prefer(
        &self,
        tx: &mut Tx<'_>,
        party: &str,
        wanted: &AccountPreferences,
    ) -> Result<(), Fault> {
        if wanted.start_sections.len() > 20 || wanted.quick_actions.len() > 20 {
            return Err(Fault::invalid("preferences"));
        }
        let list =
            |codes: &[Code]| json!(codes.iter().map(ToString::to_string).collect::<Vec<_>>());
        let sections = list(&wanted.start_sections).to_string();
        let actions = list(&wanted.quick_actions).to_string();
        let params = (
            party,
            wanted.amounts_hidden,
            &*sections,
            &*actions,
            wanted.widget_amounts,
        );
        tx.run::<SetPreferences>(params).await?;
        Ok(())
    }

    pub(crate) async fn linkable(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<ListBankAccountsResponse, Fault> {
        let settings = self.sources.settings().bounded();
        let core = within(settings.source_wait, self.sources.bank_accounts(party));
        let core = core.await.map_err(|_| Fault::down())?;
        let name = party.to_string();
        let rows = ctx
            .read_boxed::<_, Fault, _>(|rx| {
                let party = name.clone();
                Box::pin(async move { Ok(rx.all::<LinksOfParty>((&party,)).await?) })
            })
            .await?;
        let linked = Row::all(rows)?;
        let mut accounts = Vec::new();
        for account in core.iter().filter(|a| a.open).take(1000) {
            let reference = self.bank_ref(&account.reference);
            accounts.push(AccountBankAccount {
                masked_number: Masked::parse(&mask(&account.number))
                    .map_err(|_| Fault::Damaged("number"))?,
                currency: account.currency,
                linked: linked.iter().any(|l| l.opt("ref") == Some(&*reference)),
            });
        }
        Ok(ListBankAccountsResponse { accounts })
    }
}
