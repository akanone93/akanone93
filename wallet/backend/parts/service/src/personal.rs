// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The part of a module in a copy of a person's data (`CNS-045`): made when `consent` asks,
//! kept in the object store for this request and this person, and handed over by its
//! reference. The row of the module is written before the store is called, so that a stop
//! leaves no file that no row knows. The file is deleted when the request has ended.

use std::sync::Arc;

use kit_contract::PersonalData as _;
use kit_db::Context;
use kit_ids::{Clock as _, PartyId, SystemClock};
use messages::MessageModule;
use serde_json::{Value, json};
use standing::{House, Live, Residency};

use crate::files::{PART_MOST, Stored};
use crate::net::{Net, SUBMIT_PART, step};

/// What the way of a part needs beside the module.
pub(crate) struct Parts {
    pub(crate) net: Arc<Net>,
    pub(crate) stored: Option<Arc<Stored>>,
    /// The residency table of the release in force, and its day.
    pub(crate) rules: Arc<Live<(House, Residency)>>,
    pub(crate) alerts: kit_program::alerts::Alerts,
}

impl Parts {
    /// Makes and delivers the part of one request. A repeat delivers the same file. Nothing
    /// where a step is not confirmed, so that the event comes again.
    pub(crate) async fn deliver(
        &self,
        context: &mut Context,
        module: &MessageModule,
        request: &str,
        party: PartyId,
    ) -> Option<()> {
        let stored = self.stored.as_ref()?;
        let fresh = stored.reference();
        let file = module.part_file(context, request, party, &fresh).await?;
        if file.removed {
            return Some(());
        }
        if !file.stored {
            let part = module.personal_part(context, party).await;
            let bytes = part.map(|data| json!({"module": "messages", "data": data}).to_string());
            let Some(bytes) = bytes.filter(|bytes| bytes.len() <= PART_MOST) else {
                // Never a part that is cut short: staff see that it failed (`CNS-046`).
                return self.submit(request, None).await;
            };
            let owner = format!("{request}/{party}");
            // An attempt that was not confirmed may have left the file.
            stored.remove(&file.reference).await?;
            let rules = self.rules.now();
            let (house, table) = &*rules;
            let today = house.now(SystemClock.now()).0;
            let raise = |alert| self.alerts.raise(alert);
            let place = (&*file.reference, &*owner);
            stored
                .keep_as(place, table, today, bytes.as_bytes(), raise)
                .await?;
            module.part_marked(context, request, false).await?;
        }
        self.submit(request, Some(&file.reference)).await
    }

    async fn submit(&self, request: &str, reference: Option<&str>) -> Option<()> {
        let state = if reference.is_some() {
            "CONSENT_PART_STATE_DELIVERED"
        } else {
            "CONSENT_PART_STATE_FAILED"
        };
        let mut body = json!({"requestId": request, "module": "messages", "state": state});
        if let Some(reference) = reference {
            body.as_object_mut()?
                .insert("partRef".to_owned(), Value::from(reference));
        }
        let key = step(&["personal", request, "messages", state]).ok()?;
        let answer = self.net.act(SUBMIT_PART, &key, body).await.ok()?;
        (answer.get("requestId").and_then(Value::as_str) == Some(request)).then_some(())
    }

    /// Deletes the file of a request that has ended; the row says so only when the store has
    /// confirmed it.
    pub(crate) async fn forget(
        &self,
        context: &mut Context,
        module: &MessageModule,
        request: &str,
    ) -> Option<()> {
        let Some(reference) = module.part_standing(context, request).await? else {
            return Some(());
        };
        self.stored.as_ref()?.remove(&reference).await?;
        module.part_marked(context, request, true).await
    }
}
