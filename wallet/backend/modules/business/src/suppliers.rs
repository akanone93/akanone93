// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The supplier list of a company (BUS-060 to BUS-063). The module holds a reference, the
//! masked number and its keyed hash, never the account number.

use core::fmt::Write as _;

use kit_contract::{Admitted, Halt};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use serde_json::{Value, json};

use crate::access::{Acting, Member, Touches, names_of};
use crate::module::{About, whom};
use crate::module::{accept, account_id, acting, read_answer, said, tell};
use crate::once::Once;
use crate::orders::parsed;
use crate::queries::{
    ActivateSuppliers, ConfirmTheSupplier, PutSupplier, RemoveTheSupplier, SupplierPage,
};
use crate::{
    AddSupplierRequest, AddSupplierResponse, BusinessError, BusinessEvent, BusinessModule,
    BusinessSupplier, BusinessSupplierChanged, BusinessSupplierState, ChangeSupplierRequest,
    ChangeSupplierResponse, ConfirmSupplierRequest, ConfirmSupplierResponse, Fault,
    ListSuppliersRequest, ListSuppliersResponse, OutsideAccount, RemoveSupplierRequest,
    RemoveSupplierResponse, op,
};

fn refused(outcome: &str) -> Fault {
    match outcome {
        "NOT_FOUND" => Fault::not_found(),
        "FORBIDDEN" => BusinessError::RightMissing.into(),
        "SAME_PERSON" => BusinessError::SupplierSamePerson.into(),
        "EXISTS" | "STATE" => Fault::changed(),
        "REASON" => Fault::invalid("reason_ref"),
        _ => Fault::Damaged("outcome"),
    }
}

/// A new supplier, or new bank details of one that stands.
struct Put {
    id: String,
    new: bool,
    external: String,
    flow: &'static str,
}

async fn tell_supplier(
    tx: &mut Tx<'_>,
    account: &str,
    supplier: &str,
    state: BusinessSupplierState,
) -> Result<(), Fault> {
    let event = BusinessSupplierChanged {
        party_ids: whom(tx, account, About::Company).await?,
        company_id: account_id(account)?,
        supplier_id: accept(json!(supplier))?,
        state,
    };
    tell(tx, account, BusinessEvent::SupplierChanged(event)).await
}

fn supplier_of(told: &Value) -> Result<BusinessSupplier, Fault> {
    if said(told, "outcome") != "OK" {
        return Err(refused(said(told, "outcome")));
    }
    let supplier = told.get("supplier").cloned();
    accept(supplier.ok_or(Fault::Damaged("supplier"))?)
}

impl BusinessModule {
    pub(crate) async fn do_list_suppliers(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListSuppliers>,
        request: ListSuppliersRequest,
    ) -> Result<ListSuppliersResponse, Fault> {
        let names = names_of::<op::ListSuppliers>();
        let member = self.require(ctx, acting(admitted)?, &names).await?;
        let after = crate::reading::after_of(request.page_token.as_ref())?;
        self.boundaries.step_boundary(Boundary::new(
            "business.Read",
            "suppliers",
            Moment::BeforeChange,
        ));
        let row = ctx
            .transaction_boxed(Cause::operation("business.Read"), |tx| {
                let (account, after) = (member.account.clone(), after.clone());
                Box::pin(async move {
                    let params = (&*account, after.as_deref());
                    Ok::<_, Fault>(tx.optional::<SupplierPage>(params).await?)
                })
            })
            .await?;
        read_answer(&row.ok_or(Fault::Damaged("answer"))?.0)
    }

    pub(crate) async fn do_add_supplier(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AddSupplier>,
        request: AddSupplierRequest,
    ) -> Result<AddSupplierResponse, Halt<BusinessError>> {
        let put = Put {
            id: self.new_uuid(),
            new: true,
            external: request.external_ref.to_string(),
            flow: "business.AddSupplier",
        };
        let names = names_of::<op::AddSupplier>();
        let done = async {
            let (who, once) = (acting(admitted)?, Once::of(admitted, &request)?);
            let supplier = self.put(ctx, who, &once, &names, &put, "propose").await?;
            Ok(AddSupplierResponse { supplier })
        };
        done.await
            .map_err(|fault| crate::fault::halt(fault, &put.external))
    }

    pub(crate) async fn do_change_supplier(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ChangeSupplier>,
        request: ChangeSupplierRequest,
    ) -> Result<ChangeSupplierResponse, Halt<BusinessError>> {
        let put = Put {
            id: request.supplier_id.to_string(),
            new: false,
            external: request.external_ref.to_string(),
            flow: "business.ChangeSupplier",
        };
        let names = names_of::<op::ChangeSupplier>();
        let done = async {
            let (who, once) = (acting(admitted)?, Once::of(admitted, &request)?);
            let supplier = self.put(ctx, who, &once, &names, &put, "change").await?;
            Ok(ChangeSupplierResponse { supplier })
        };
        done.await
            .map_err(|fault| crate::fault::halt(fault, &put.external))
    }

    /// The name check outside, then the entry under the rights of that moment.
    async fn put(
        &self,
        ctx: &mut Context,
        who: Acting,
        once: &Once,
        names: &[&str],
        put: &Put,
        step: &'static str,
    ) -> Result<BusinessSupplier, Fault> {
        self.boundaries
            .step_boundary(Boundary::new(put.flow, "check_name", Moment::BeforeChange));
        let first = ctx
            .transaction_boxed(Cause::operation(put.flow), |tx| {
                Box::pin(async move {
                    if let Some(answer) = once.first::<AddSupplierResponse>(tx).await? {
                        return Ok(Some(answer.supplier));
                    }
                    self.require_in(tx, who, names, Touches::default()).await?;
                    Ok::<_, Fault>(None)
                })
            })
            .await?;
        if let Some(supplier) = first {
            return Ok(supplier);
        }
        self.boundaries
            .step_boundary(Boundary::new(put.flow, "check_name", Moment::BeforeSending));
        let found = self
            .others
            .outside_account(who.organisation, &put.external)
            .await?
            .ok_or(Fault::not_found())?;
        self.boundaries
            .step_boundary(Boundary::new(put.flow, step, Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(put.flow), |tx| {
            let found = &found;
            Box::pin(async move {
                if let Some(answer) = once.first::<AddSupplierResponse>(tx).await? {
                    return Ok(answer.supplier);
                }
                let member = self.require_in(tx, who, names, Touches::default()).await?;
                let supplier = self.entry(tx, who, &member, put, found).await?;
                let answer = AddSupplierResponse { supplier };
                once.keep(tx, &answer).await?;
                Ok::<_, Fault>(answer.supplier)
            })
        })
        .await
    }

    async fn entry(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        member: &Member,
        put: &Put,
        found: &OutsideAccount,
    ) -> Result<BusinessSupplier, Fault> {
        let mut hash = String::with_capacity(64);
        for byte in found.hash {
            write!(hash, "{byte:02x}").map_err(|_| Fault::Damaged("hash"))?;
        }
        let person = who.person.to_string();
        let params = (
            put.new,
            &*put.id,
            &*member.account,
            &*person,
            &*put.external,
            found.masked.as_str(),
            &*hash,
            found.name_check.code(),
        );
        let row = tx.optional::<PutSupplier>(params).await?;
        let told = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        let supplier = supplier_of(&told)?;
        tell_supplier(tx, &member.account, &put.id, supplier.state).await?;
        Ok(supplier)
    }

    pub(crate) async fn do_confirm_supplier(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ConfirmSupplier>,
        request: ConfirmSupplierRequest,
    ) -> Result<ConfirmSupplierResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::ConfirmSupplier>();
        let member = self.require_in(tx, who, &names, Touches::default()).await?;
        let (id, person) = (request.supplier_id.to_string(), who.person.to_string());
        let reason = request.reason_ref.as_ref().map(ToString::to_string);
        let wait = crate::account::seconds(self.settings.supplier_wait)?;
        let params = (&*member.account, &*id, &*person, reason.as_deref(), wait);
        let row = tx.optional::<ConfirmTheSupplier>(params).await?;
        let told = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        let supplier = supplier_of(&told)?;
        tell_supplier(tx, &member.account, &id, supplier.state).await?;
        let answer = ConfirmSupplierResponse { supplier };
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.ConfirmSupplier",
            "confirm_supplier",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    pub(crate) async fn do_remove_supplier(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RemoveSupplier>,
        request: RemoveSupplierRequest,
    ) -> Result<RemoveSupplierResponse, Halt<BusinessError>> {
        let record = request.supplier_id.to_string();
        self.remove(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &record))
    }

    async fn remove(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RemoveSupplier>,
        request: RemoveSupplierRequest,
    ) -> Result<RemoveSupplierResponse, Fault> {
        let flow = "business.RemoveSupplier";
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        let id = request.supplier_id.to_string();
        self.boundaries
            .step_boundary(Boundary::new(flow, "remove_supplier", Moment::BeforeChange));
        self.boundaries
            .step_boundary(Boundary::new(flow, "return_orders", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(flow), |tx| {
            let (once, id) = (&once, &id);
            Box::pin(async move {
                if let Some(answer) = once.first(tx).await? {
                    return Ok(answer);
                }
                let names = names_of::<op::RemoveSupplier>();
                let member = self.require_in(tx, who, &names, Touches::default()).await?;
                let person = who.person.to_string();
                let params = (&*member.account, &**id, &*person);
                let row = tx.optional::<RemoveTheSupplier>(params).await?;
                match row.as_ref().map(|row| row.0.as_str()) {
                    Some("OK") => {}
                    Some(other) => return Err(refused(other)),
                    None => return Err(Fault::Damaged("answer")),
                }
                let state = BusinessSupplierState::Removed;
                tell_supplier(tx, &member.account, id, state).await?;
                let answer = RemoveSupplierResponse { state };
                once.keep(tx, &answer).await?;
                Ok::<_, Fault>(answer)
            })
        })
        .await
    }

    /// The work of the worker: suppliers whose waiting time has passed become active.
    ///
    /// # Errors
    /// The database.
    pub async fn run_suppliers(&self, ctx: &mut Context) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.suppliers",
            "activate",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.suppliers"), |tx| {
            Box::pin(async move {
                tx.optional::<ActivateSuppliers>((100,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}
