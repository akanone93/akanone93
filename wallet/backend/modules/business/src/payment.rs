// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Single payments and mandates that wait for a second person (§4.1, BUS-023).

use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};

use crate::access::{Acting, Member, Touches, member_in};
use crate::orders::{NewOrder, Sent};
use crate::{BusinessError, BusinessModule, BusinessOrderKind, Facts, Fault};

impl BusinessModule {
    /// Whether the rules must take this receiver for a new supplier. An own account never is.
    pub(crate) async fn is_new_supplier(
        &self,
        _: &mut Tx<'_>,
        member: &Member,
        target: &str,
    ) -> Result<bool, Fault> {
        let own = member.wallets.iter().any(|wallet| wallet == target);
        core::future::ready(Ok(!own)).await
    }

    /// `movement.awaitingApproval` of a payment or of a mandate of a company: the order with
    /// the approvers that the rules ask for its amount, for a mandate its largest.
    ///
    /// # Errors
    /// Nobody can be asked, the creator may not pay this from that account (`BUS-012`), or too
    /// few persons could approve it (`BUS-017`); then there is no order.
    pub async fn awaits_approval(&self, ctx: &mut Context, content_id: &str) -> Result<(), Fault> {
        let flow = "business.orders";
        let kind = match content_id.split_once('_') {
            Some(("mov", _)) => BusinessOrderKind::Payment,
            Some(("mnd", _)) => BusinessOrderKind::Mandate,
            _ => return Err(Fault::invalid("content_id")),
        };
        self.boundaries
            .step_boundary(Boundary::new(flow, "read_facts", Moment::BeforeSending));
        let facts = self.others.facts(content_id).await?;
        self.boundaries
            .step_boundary(Boundary::new(flow, "create_order", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(flow), |tx| {
            let facts = &facts;
            Box::pin(async move { self.order_of(tx, content_id, kind, facts).await })
        })
        .await?;
        Ok(())
    }

    async fn order_of(
        &self,
        tx: &mut Tx<'_>,
        content_id: &str,
        kind: BusinessOrderKind,
        facts: &Facts,
    ) -> Result<Sent, Fault> {
        let who = Acting {
            organisation: facts.organisation,
            person: facts.creator,
        };
        let member = member_in(tx, who, true).await?;
        let wallet = facts.wallet.to_string();
        let touches = Touches {
            wallet: Some(&wallet),
            amount: Some(facts.amount),
        };
        if !member.may(&["company.payments.create"], true, touches) {
            return Err(BusinessError::RightMissing.into());
        }
        let new_supplier = self.is_new_supplier(tx, &member, &facts.target).await?;
        let order = NewOrder {
            account: &member.account,
            creator: facts.creator,
            kind,
            service: "payments",
            content_id,
            wallet: &wallet,
            amount: facts.amount,
            movement_type: Some(&facts.movement_type),
            new_supplier,
            supplier: None,
            content_hash: &facts.content_hash,
            urgent: false,
            execute_on: None,
            deadline: facts.deadline,
        };
        self.create_order(tx, &order).await
    }
}
