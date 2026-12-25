// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the database has noted for the earlier approvers (BUS-021) and for the administrators
//! (BUS-023): told by the worker, once each.

use kit_db::Tx;
use serde_json::{Value, json};

use crate::module::{accept, account_id, said, tell};
use crate::orders::parsed;
use crate::queries::TakeNotices;
use crate::{BusinessEvent, BusinessMandatesOutdated, BusinessOrderReturned, Fault};

/// Writes the events of the notices that are still open, in the transaction that marks them.
pub(crate) async fn tell_notices(tx: &mut Tx<'_>) -> Result<(), Fault> {
    let row = tx.optional::<TakeNotices>((100,)).await?;
    let due = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
    for one in due.as_array().into_iter().flatten() {
        let account = said(one, "account");
        let list = |key: &str| one.get(key).and_then(Value::as_array).into_iter().flatten();
        let parties = list("parties")
            .cloned()
            .map(accept)
            .collect::<Result<_, _>>()?;
        let mut orders = list("orders").cloned();
        let event = if said(one, "kind") == "returned" {
            let order = orders.next().ok_or(Fault::Damaged("notice"))?;
            BusinessEvent::OrderReturned(BusinessOrderReturned {
                company_id: account_id(account)?,
                order_id: accept(json!(order))?,
                party_ids: parties,
            })
        } else {
            BusinessEvent::MandatesOutdated(BusinessMandatesOutdated {
                company_id: account_id(account)?,
                order_ids: orders.map(accept).collect::<Result<_, _>>()?,
                party_ids: parties,
            })
        };
        tell(tx, account, event).await?;
    }
    Ok(())
}
