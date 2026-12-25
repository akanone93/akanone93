// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The test area of a partner (`MKT-015`): customers and money that are numbers of this schema
//! and of nothing else, and keys that count there only.

use kit_contract::{Admitted, Hash};
use kit_db::{Context, Tx};
use kit_ids::PartnerId;

use crate::module::read_answer;
use crate::once::Once;
use crate::queries::{
    AddTestCustomers, ClearTestCustomers, EndTestKeys, KeyOwner, TestCustomers, TestKeys,
};
use crate::{
    Fault, GetTestAreaRequest, GetTestAreaResponse, MarketKeyEnvironment, MarketModule,
    ResetTestAreaRequest, ResetTestAreaResponse, op,
};

/// The test customers of a first state.
const CUSTOMERS: i64 = 3;

fn parsed(rows: &[(String,)]) -> Result<Vec<serde_json::Value>, Fault> {
    rows.iter()
        .map(|row| serde_json::from_str(&row.0).map_err(|_| Fault::Damaged("test area")))
        .collect()
}

impl MarketModule {
    /// Brings the test area into its first state.
    pub(crate) async fn first_test_area(
        &self,
        tx: &mut Tx<'_>,
        partner: &str,
    ) -> Result<(), Fault> {
        let money = self.settings.test_balance;
        tx.run::<ClearTestCustomers>((partner,)).await?;
        let values = (
            partner,
            money.currency().code(),
            money.minor_units(),
            CUSTOMERS,
        );
        tx.run::<AddTestCustomers>(values).await?;
        tx.run::<EndTestKeys>((partner,)).await?;
        Ok(())
    }

    pub(crate) async fn test_area(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetTestArea>,
        request: &GetTestAreaRequest,
    ) -> Result<GetTestAreaResponse, Fault> {
        let (organisation, _) = self.acting(admitted, "company.partner.view").await?;
        let id = request.partner_id.to_string();
        self.own_record(ctx, &id, organisation).await?;
        let id = &id;
        let (customers, keys) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let customers = rx.all::<TestCustomers>((id,)).await?;
                    let keys = rx.all::<TestKeys>((id,)).await?;
                    Ok::<_, Fault>((customers, keys))
                })
            })
            .await?;
        let answer = serde_json::json!({
            "addresses": self.settings.test_addresses,
            "keys": parsed(&keys)?,
            "customers": parsed(&customers)?,
        });
        read_answer(&answer.to_string())
    }

    pub(crate) async fn reset_area(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ResetTestArea>,
        request: &ResetTestAreaRequest,
    ) -> Result<ResetTestAreaResponse, Fault> {
        let (organisation, _) = self.acting(admitted, "company.partner.create").await?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let id = request.partner_id.to_string();
        let state = self.own_partner(tx, &id, organisation).await?;
        if !matches!(state.as_str(), "active" | "suspended") {
            return Err(Fault::changed());
        }
        self.first_test_area(tx, &id).await?;
        let rows = tx.all::<TestCustomers>((&id,)).await?;
        let answer = serde_json::json!({ "customers": parsed(&rows)? });
        let answer: ResetTestAreaResponse = read_answer(&answer.to_string())?;
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    /// The partner whose key of this environment has this fingerprint, if the key has not
    /// ended: a test key never answers for live data, nor the reverse (`MKT-015`).
    ///
    /// # Errors
    /// Those of the database.
    pub async fn key_owner(
        &self,
        ctx: &mut Context,
        fingerprint: &Hash,
        environment: MarketKeyEnvironment,
    ) -> Result<Option<PartnerId>, Fault> {
        let fingerprint = fingerprint.to_string();
        let (fingerprint, word) = (&fingerprint, environment.code());
        let row = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.optional::<KeyOwner>((fingerprint, word)).await })
            })
            .await?;
        row.map(|(id,)| PartnerId::parse(&id).map_err(|_| Fault::Damaged("partner")))
            .transpose()
    }
}
