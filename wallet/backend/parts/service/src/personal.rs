// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The part of a module in a copy of a person's data (`CNS-045`): made when `consent` asks,
//! kept in the object store for this request and this person, and handed over by its
//! reference. The row of the module is written before the store is called, so that a stop
//! leaves no file that no row knows. The file is deleted when the request has ended.

use core::pin::Pin;
use std::sync::Arc;

use kit_contract::{PersonalParts, UuidText};
use kit_db::Context;
use kit_ids::{CalendarDate, Clock as _, PartyId, SystemClock};
use serde_json::{Value, json};
use standing::{House, Residency};

use crate::around::Around;
use crate::files::{PART_MOST, Stored};
use crate::net::{Net, SUBMIT_PART, step};

/// Hands a part to `consent`; nothing where it has not confirmed it.
pub(crate) trait Takes: Send + Sync {
    fn take<'a>(
        &'a self,
        key: &'a UuidText,
        body: Value,
    ) -> Pin<Box<dyn Future<Output = Option<Value>> + Send + 'a>>;
}

impl Takes for Net {
    fn take<'a>(
        &'a self,
        key: &'a UuidText,
        body: Value,
    ) -> Pin<Box<dyn Future<Output = Option<Value>> + Send + 'a>> {
        Box::pin(async move { self.act(SUBMIT_PART, key, body).await.ok() })
    }
}

/// The residency table of the release in force, and its day.
pub(crate) type Rules = Arc<dyn Fn() -> (CalendarDate, Residency) + Send + Sync>;

/// What the way of a part needs beside the module.
pub(crate) struct Parts {
    pub(crate) consent: Arc<dyn Takes>,
    pub(crate) stored: Option<Arc<Stored>>,
    pub(crate) rules: Rules,
    pub(crate) alerts: kit_program::alerts::Alerts,
}

impl Parts {
    /// The way of the program of one module, under its register of settings.
    pub(crate) fn of(
        around: &Around,
        register: &'static str,
        alerts: &kit_program::alerts::Alerts,
    ) -> Result<Arc<Self>, kit_program::run::StartFault> {
        let live = around.live_released(register, |around, _, release| {
            Ok((House::of(&around.own, release)?, Residency::of(release)?))
        })?;
        let rules: Rules = Arc::new(move || {
            let rules = live.now();
            let (house, table) = &*rules;
            (house.now(SystemClock.now()).0, table.clone())
        });
        Ok(Arc::new(Self {
            consent: around.net.clone(),
            stored: around.stored.clone(),
            rules,
            alerts: alerts.clone(),
        }))
    }

    /// Answers `consent.partRequested` for one module. Only a copy makes a copy. A deletion is
    /// reported as failed, since no module has a step of its own for it here: never a copy,
    /// never delivered. Nothing for an unknown or missing kind, so that the event stays.
    pub(crate) async fn requested(
        &self,
        context: &mut Context,
        name: &str,
        module: &dyn PersonalParts,
        kind: &str,
        request: &str,
        party: PartyId,
    ) -> Option<()> {
        match kind {
            "CONSENT_REQUEST_TYPE_COPY" | "CONSENT_REQUEST_TYPE_PORTABILITY" => {
                self.deliver(context, name, module, request, party).await
            }
            "CONSENT_REQUEST_TYPE_DELETION" => self.submit(name, request, None).await,
            _ => None,
        }
    }

    /// Makes and delivers the part of one request. A repeat delivers the same file. Nothing
    /// where a step is not confirmed, so that the event comes again.
    async fn deliver(
        &self,
        context: &mut Context,
        name: &str,
        module: &dyn PersonalParts,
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
            let bytes = part.map(|data| json!({"module": name, "data": data}).to_string());
            let Some(bytes) = bytes.filter(|bytes| bytes.len() <= PART_MOST) else {
                // Never a part that is cut short: staff see that it failed (`CNS-046`).
                return self.submit(name, request, None).await;
            };
            let owner = format!("{request}/{party}");
            // An attempt that was not confirmed may have left the file.
            stored.remove(&file.reference).await?;
            let (today, table) = (self.rules)();
            let raise = |alert| self.alerts.raise(alert);
            let place = (&*file.reference, &*owner);
            stored
                .keep_as(place, &table, today, bytes.as_bytes(), raise)
                .await?;
            module.part_marked(context, request, false).await?;
        }
        self.submit(name, request, Some(&file.reference)).await
    }

    async fn submit(&self, name: &str, request: &str, reference: Option<&str>) -> Option<()> {
        let state = if reference.is_some() {
            "CONSENT_PART_STATE_DELIVERED"
        } else {
            "CONSENT_PART_STATE_FAILED"
        };
        let mut body = json!({"requestId": request, "module": name, "state": state});
        if let Some(reference) = reference {
            body.as_object_mut()?
                .insert("partRef".to_owned(), Value::from(reference));
        }
        let key = step(&["personal", request, name, state]).ok()?;
        let answer = self.consent.take(&key, body).await?;
        (answer.get("requestId").and_then(Value::as_str) == Some(request)).then_some(())
    }

    /// Deletes the file of a request that has ended, and records that it has ended. The row says
    /// that the file is gone only when the store has confirmed it.
    pub(crate) async fn forget(
        &self,
        context: &mut Context,
        module: &dyn PersonalParts,
        request: &str,
        party: PartyId,
    ) -> Option<()> {
        if let Some(reference) = module.part_standing(context, request).await? {
            self.stored.as_ref()?.remove(&reference).await?;
            return module.part_marked(context, request, true).await;
        }
        module.part_closed(context, request, party).await
    }
}

#[cfg(test)]
#[path = "personal_tests.rs"]
mod tests;
