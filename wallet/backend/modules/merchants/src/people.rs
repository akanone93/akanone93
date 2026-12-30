// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Shops, tills, the persons who work there, and their shifts (MER-010 to MER-017).

use kit_contract::Admitted;
use kit_db::Context;
use kit_errors::GeneralError;
use serde_json::{Value, json};

use crate::fault::Fault;
use crate::{
    AddCashierRequest, AddCashierResponse, AddShopRequest, AddShopResponse, AddTillRequest,
    AddTillResponse, CloseShiftRequest, CloseShiftResponse, MerchantModule, OpenShiftRequest,
    OpenShiftResponse, Outside, RemoveAccessRequest, RemoveAccessResponse, UpdateAccessRequest,
    UpdateAccessResponse, UpdateShopRequest, UpdateShopResponse, UpdateTillRequest,
    UpdateTillResponse, op,
};

impl<O: Outside> MerchantModule<O> {
    pub(crate) async fn new_shop(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AddShop>,
        request: AddShopRequest,
    ) -> Result<AddShopResponse, Fault> {
        let given = json!({"shopsMax": self.values().await?.shops_max});
        self.change(ctx, admitted, &request, "add_shop", given)
            .await
    }

    pub(crate) async fn new_till(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AddTill>,
        request: AddTillRequest,
    ) -> Result<AddTillResponse, Fault> {
        let given = json!({"tillsMax": self.values().await?.tills_max});
        self.change(ctx, admitted, &request, "add_till", given)
            .await
    }

    pub(crate) async fn change_shop(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::UpdateShop>,
        request: UpdateShopRequest,
    ) -> Result<UpdateShopResponse, Fault> {
        self.change(ctx, admitted, &request, "update_shop", Value::Null)
            .await
    }

    pub(crate) async fn change_till(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::UpdateTill>,
        request: UpdateTillRequest,
    ) -> Result<UpdateTillResponse, Fault> {
        self.change(ctx, admitted, &request, "update_till", Value::Null)
            .await
    }

    /// The person is known to the institution; the relation at `parties` follows (MER-011).
    pub(crate) async fn add_person(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AddCashier>,
        request: AddCashierRequest,
    ) -> Result<AddCashierResponse, Fault> {
        if !self.outside.known(request.party_id).await? {
            return Err(GeneralError::InvalidRequest { field: "partyId" }.into());
        }
        let given = json!({"fresh": true});
        let answer = self
            .change(ctx, admitted, &request, "give_access", given)
            .await?;
        let _later = self.run_errands(ctx).await;
        Ok(answer)
    }

    pub(crate) async fn change_person(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::UpdateAccess>,
        request: UpdateAccessRequest,
    ) -> Result<UpdateAccessResponse, Fault> {
        let given = json!({"fresh": false});
        self.change(ctx, admitted, &request, "give_access", given)
            .await
    }

    pub(crate) async fn end_person(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RemoveAccess>,
        request: RemoveAccessRequest,
    ) -> Result<RemoveAccessResponse, Fault> {
        let answer = self
            .change(ctx, admitted, &request, "remove_access", Value::Null)
            .await?;
        let _later = self.run_errands(ctx).await;
        Ok(answer)
    }

    pub(crate) async fn begin_shift(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::OpenShift>,
        request: OpenShiftRequest,
    ) -> Result<OpenShiftResponse, Fault> {
        self.change(ctx, admitted, &request, "open_shift", Value::Null)
            .await
    }

    pub(crate) async fn end_shift(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CloseShift>,
        request: CloseShiftRequest,
    ) -> Result<CloseShiftResponse, Fault> {
        self.change(ctx, admitted, &request, "close_shift", Value::Null)
            .await
    }
}
