// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The part of `messages` in a copy of a person's data (`CNS-045`, `CNS-047`): the inbox and
//! the choices of the person, as the person sees them, and the record of the file that holds
//! them.

use core::pin::Pin;

use kit_contract::{PersonalData, Wire as _};
use kit_db::{Context, RowId};
use kit_ids::PartyId;
use serde_json::{Value, json};

use crate::MessageModule;
use crate::fault::Fault;
use crate::queries::{self, PersonalPage, Preferences};

/// Rows of one page, and the most pages: a person with more gets no part from here.
const PAGE: i64 = 200;
const PAGES: usize = 100;

impl PersonalData for MessageModule {
    fn personal_part<'a>(
        &'a self,
        context: &'a mut Context,
        party: PartyId,
    ) -> Pin<Box<dyn Future<Output = Option<Value>> + Send + 'a>> {
        Box::pin(async move { self.gathered(context, party).await.ok().flatten() })
    }
}

impl MessageModule {
    async fn gathered(
        &self,
        context: &mut Context,
        party: PartyId,
    ) -> Result<Option<Value>, Fault> {
        let id = RowId::new(party.to_bytes());
        let mut after = RowId::new([0; 16]);
        let mut messages = Vec::new();
        let mut complete = false;
        for _ in 0..PAGES {
            let rows = context
                .read_boxed::<_, Fault, _>(|tx| {
                    Box::pin(async move { Ok(tx.all::<PersonalPage>((id, after, PAGE)).await?) })
                })
                .await?;
            complete = i64::try_from(rows.len()).is_ok_and(|read| read < PAGE);
            for row in rows {
                after = row.0;
                messages.push(self.entry(row)?.write());
            }
            if complete {
                break;
            }
        }
        let choices = context
            .read_boxed::<_, Fault, _>(|tx| {
                Box::pin(async move { Ok(tx.all::<Preferences>((id,)).await?) })
            })
            .await?;
        let choices: Vec<Value> = choices
            .into_iter()
            .map(|(topic, channels, marketing, detail)| {
                json!({"topic": topic, "channels": channels, "marketingOn": marketing,
                    "lockScreenDetail": detail})
            })
            .collect();
        Ok(complete.then(|| json!({"messages": messages, "preferences": choices})))
    }
}

kit_contract::part_records!(MessageModule, Fault, "message.PersonalPart");
