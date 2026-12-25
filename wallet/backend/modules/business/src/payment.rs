// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Single payments and mandates that wait for a second person (§4.1, BUS-023).

use kit_contract::{Admitted, Halt};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::WalletId;

use crate::access::{Acting, Member, Touches, member_in, names_of};
use crate::module::{accept, acting};
use crate::once::Once;
use crate::orders::{NewOrder, Sent, parsed};
use crate::queries::SupplierOf;
use crate::{
    BusinessError, BusinessModule, BusinessOrderKind, BusinessRequirement, BusinessSupplier,
    BusinessSupplierState, Facts, Fault, PreparePaymentRequest, PreparePaymentResponse, op,
};

/// What the rules say of a prepared payment, or the answer that its key already has.
enum Resolved {
    Answered(PreparePaymentResponse),
    Ask(BusinessRequirement, Option<BusinessSupplierState>),
}

impl BusinessModule {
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
        let found = self.supplier(tx, &member, None, &facts.target).await?;
        if found
            .as_ref()
            .is_some_and(|s| s.state != BusinessSupplierState::Active)
        {
            return Err(BusinessError::SupplierNotUsable.into());
        }
        let own = member.wallets.contains(&facts.target);
        let new_supplier = found.is_none() && !own;
        let supplier = found.map(|s| s.supplier_id.to_string());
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
            supplier: supplier.as_deref(),
            content_hash: &facts.content_hash,
            urgent: false,
            execute_on: None,
            deadline: facts.deadline,
        };
        self.create_order(tx, &order).await
    }
    pub(crate) async fn do_prepare_payment(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PreparePayment>,
        request: PreparePaymentRequest,
    ) -> Result<PreparePaymentResponse, Halt<BusinessError>> {
        let record = request.source_wallet.to_string();
        self.prepare(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &record))
    }

    async fn prepare(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PreparePayment>,
        request: PreparePaymentRequest,
    ) -> Result<PreparePaymentResponse, Fault> {
        let flow = "business.PreparePayment";
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if request.amount.minor_units() <= 0 {
            return Err(Fault::invalid("amount"));
        }
        self.boundaries
            .step_boundary(Boundary::new(flow, "resolve_rules", Moment::BeforeChange));
        let resolved = ctx
            .transaction_boxed(Cause::operation(flow), |tx| {
                let (once, request) = (&once, &request);
                Box::pin(async move { self.resolve(tx, who, once, request).await })
            })
            .await?;
        let (required, supplier_state) = match resolved {
            Resolved::Answered(answer) => return Ok(answer),
            Resolved::Ask(required, state) => (required, state),
        };
        self.boundaries
            .step_boundary(Boundary::new(flow, "quote", Moment::BeforeSending));
        let target = request.target_id.to_string();
        let wallet: WalletId = request.source_wallet;
        let quoted = self
            .others
            .quote(
                who.organisation,
                who.person,
                wallet,
                &target,
                request.amount,
                &required,
            )
            .await?;
        let answer = PreparePaymentResponse {
            quote_id: quoted.quote,
            required,
            fee: quoted.fee,
            supplier_state,
        };
        self.boundaries
            .step_boundary(Boundary::new(flow, "quote", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(flow), |tx| {
            let (once, answer) = (&once, &answer);
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(first);
                }
                once.keep(tx, answer).await?;
                Ok::<_, Fault>(answer.clone())
            })
        })
        .await
    }

    async fn resolve(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        once: &Once,
        request: &PreparePaymentRequest,
    ) -> Result<Resolved, Fault> {
        if let Some(answer) = once.first(tx).await? {
            return Ok(Resolved::Answered(answer));
        }
        let member = member_in(tx, who, true).await?;
        let wallet = request.source_wallet.to_string();
        // An account of another company does not exist for this one.
        if !member.wallets.contains(&wallet) {
            return Err(Fault::not_found());
        }
        let names = names_of::<op::PreparePayment>();
        let touches = Touches {
            wallet: Some(&wallet),
            amount: Some(request.amount),
        };
        self.require_in(tx, who, &names, touches).await?;
        let target = request.target_id.to_string();
        let supplier = request.supplier_id.as_ref().map(ToString::to_string);
        let (new_supplier, state) = self
            .receiver(tx, &member, supplier.as_deref(), &target)
            .await?;
        let required = self
            .requirement(
                tx,
                &member.account,
                None,
                &wallet,
                request.amount,
                new_supplier,
                false,
            )
            .await?;
        Ok(Resolved::Ask(required, state))
    }

    /// Whether the receiver of a prepared payment is new for the rules, and the state of the
    /// supplier that the request names. Other details than the saved ones make it new
    /// (BUS-062); a supplier that still waits cannot be paid (BUS-061).
    async fn receiver(
        &self,
        tx: &mut Tx<'_>,
        member: &Member,
        supplier: Option<&str>,
        target: &str,
    ) -> Result<(bool, Option<BusinessSupplierState>), Fault> {
        let found = self.supplier(tx, member, supplier, target).await?;
        let Some(found) = found else {
            if supplier.is_some() {
                return Err(Fault::not_found());
            }
            let own = member.wallets.iter().any(|wallet| wallet == target);
            return Ok((!own, None));
        };
        if found.state != BusinessSupplierState::Active {
            return Err(BusinessError::SupplierNotUsable.into());
        }
        let same = found.external_ref.to_string() == target;
        Ok((!same, Some(found.state)))
    }

    /// The supplier with this ID, or else the one whose saved account is the receiver.
    async fn supplier(
        &self,
        tx: &mut Tx<'_>,
        member: &Member,
        supplier: Option<&str>,
        target: &str,
    ) -> Result<Option<BusinessSupplier>, Fault> {
        let params = (&*member.account, supplier, target);
        let row = tx.optional::<SupplierOf>(params).await?;
        row.and_then(|row| row.0)
            .map(|text| accept(parsed(&text)?))
            .transpose()
    }
}
