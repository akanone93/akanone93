// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading orders (BUS-026). A list shows only what belongs to accounts that a right of the
//! person covers; an order outside them looks like one that does not exist.

use kit_contract::{Admitted, Channel, Token, UuidText};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use serde_json::{Value, json};

use crate::access::{Acting, Member, Touches, member_in, names_of};
use crate::module::{acting, is_staff, read_answer, said};
use crate::orders::parsed;
use crate::queries::{OneOrder, OrderPage, WaitingPage};
use crate::{
    BusinessModule, Fault, GetOrderRequest, GetOrderResponse, ListOrdersRequest,
    ListOrdersResponse, ListWaitingRequest, ListWaitingResponse, op,
};

/// The entry after which a page goes on; a token is one that the module has given.
pub(crate) fn after_of(token: Option<&Token>) -> Result<Option<String>, Fault> {
    let Some(token) = token else {
        return Ok(None);
    };
    let id = UuidText::parse(token.as_str()).map_err(|_| Fault::invalid("page_token"))?;
    Ok(Some(id.as_str().to_owned()))
}

/// Whether the right of the person covers orders of this service on this account. An order of
/// files or salaries also needs the right on that service.
fn covers(member: &Member, names: &[&str], service: &str, wallet: &str) -> bool {
    let touches = Touches {
        wallet: Some(wallet),
        amount: None,
    };
    let own = match service {
        "payments" => None,
        "salary" => Some("company.salary.view"),
        _ => Some("company.files.view"),
    };
    member.may(names, false, touches) && own.is_none_or(|own| member.may(&[own], false, touches))
}

fn visible<'m>(member: &'m Member, names: &[&str], service: &str) -> Vec<&'m str> {
    member
        .wallets
        .iter()
        .map(String::as_str)
        .filter(|wallet| covers(member, names, service, wallet))
        .collect()
}

impl BusinessModule {
    /// The one JSON of a reading that runs in a transaction of its own.
    async fn page<F>(&self, ctx: &mut Context, work: F) -> Result<Option<String>, Fault>
    where
        F: for<'t, 'c> Fn(
                &'t mut Tx<'c>,
            ) -> core::pin::Pin<
                Box<dyn Future<Output = Result<Option<String>, Fault>> + Send + 't>,
            > + Send
            + Sync,
    {
        self.boundaries.step_boundary(Boundary::new(
            "business.Read",
            "orders",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.Read"), work)
            .await
    }

    pub(crate) async fn do_list_orders(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListOrders>,
        request: ListOrdersRequest,
    ) -> Result<ListOrdersResponse, Fault> {
        let asked = request.account_id.map(|id| id.to_string());
        let (account, lists) = if is_staff(admitted) {
            let account = asked.ok_or(Fault::invalid("account_id"))?;
            (account, None)
        } else {
            let names = names_of::<op::ListOrders>();
            let member = self.require(ctx, acting(admitted)?, &names).await?;
            if asked.is_some_and(|other| other != member.account) {
                return Err(Fault::not_found());
            }
            let lists = ["payments", "files", "salary"].map(|service| {
                let wallets = visible(&member, &names, service);
                wallets.into_iter().map(str::to_owned).collect::<Vec<_>>()
            });
            (member.account.clone(), Some(lists))
        };
        let state = request.state.map(|state| state.code().to_owned());
        let after = after_of(request.page_token.as_ref())?;
        let lists = self.lists_of(ctx, &account, lists).await?;
        let text = self
            .page(ctx, |tx| {
                let (account, state, after) = (account.clone(), state.clone(), after.clone());
                let lists = lists.clone();
                Box::pin(async move {
                    let [payments, files, salary] = &lists;
                    let payments: Vec<&str> = payments.iter().map(String::as_str).collect();
                    let files: Vec<&str> = files.iter().map(String::as_str).collect();
                    let salary: Vec<&str> = salary.iter().map(String::as_str).collect();
                    let params = (
                        &*account,
                        state.as_deref(),
                        after.as_deref(),
                        &*payments,
                        &*files,
                        &*salary,
                    );
                    Ok(tx.optional::<OrderPage>(params).await?.map(|row| row.0))
                })
            })
            .await?;
        read_answer(&text.ok_or(Fault::Damaged("answer"))?)
    }

    /// The accounts per service that a reader sees: those given, or for staff all of the
    /// company.
    async fn lists_of(
        &self,
        ctx: &mut Context,
        account: &str,
        lists: Option<[Vec<String>; 3]>,
    ) -> Result<[Vec<String>; 3], Fault> {
        if let Some(lists) = lists {
            return Ok(lists);
        }
        let row = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    rx.optional::<crate::queries::GetAccountRecord>((account,))
                        .await
                })
            })
            .await?;
        let record = parsed(&row.ok_or(Fault::not_found())?.0)?;
        let found = record
            .pointer("/account/walletIds")
            .or(record.get("walletIds"));
        let wallets: Vec<String> = found
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|w| w.as_str().map(str::to_owned))
            .collect();
        Ok([wallets.clone(), wallets.clone(), wallets])
    }

    pub(crate) async fn do_get_order(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetOrder>,
        request: GetOrderRequest,
    ) -> Result<GetOrderResponse, Fault> {
        let order = request.order_id.to_string();
        let names = names_of::<op::GetOrder>();
        let member = if is_staff(admitted) {
            None
        } else {
            Some(self.require(ctx, acting(admitted)?, &names).await?)
        };
        let account = member.as_ref().map(|member| member.account.clone());
        let text = self
            .page(ctx, |tx| {
                let (account, order) = (account.clone(), order.clone());
                Box::pin(async move {
                    let params = (account.as_deref(), &*order);
                    Ok(tx.optional::<OneOrder>(params).await?.and_then(|row| row.0))
                })
            })
            .await?;
        let found = parsed(&text.ok_or(Fault::not_found())?)?;
        if let Some(member) = member {
            let (service, wallet) = (said(&found, "service"), said(&found, "wallet"));
            if !covers(&member, &names, service, wallet) {
                return Err(Fault::not_found());
            }
        }
        read_answer(&json!({ "order": found.get("order") }).to_string())
    }

    pub(crate) async fn do_list_waiting(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListWaiting>,
        request: ListWaitingRequest,
    ) -> Result<ListWaitingResponse, Fault> {
        let who: Acting = acting(admitted)?;
        let names = names_of::<op::ListWaiting>();
        self.require(ctx, who, &names).await?;
        let after = after_of(request.page_token.as_ref())?;
        let (person, today) = (who.person.to_string(), self.today());
        // On USSD only payments are listed: nothing else can be decided there (BUS-122).
        let ussd = admitted.principal().channel() == Channel::Ussd;
        let text = self
            .page(ctx, |tx| {
                let (person, today, after) = (person.clone(), today.clone(), after.clone());
                Box::pin(async move {
                    let member = member_in(tx, who, false).await?;
                    let params = (&*member.account, &*person, &*today, after.as_deref(), ussd);
                    Ok(tx.optional::<WaitingPage>(params).await?.map(|row| row.0))
                })
            })
            .await?;
        read_answer(&text.ok_or(Fault::Damaged("answer"))?)
    }
}
