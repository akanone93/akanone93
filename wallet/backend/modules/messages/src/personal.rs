// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The part of `messages` in a copy of a person's data (`CNS-045`, `CNS-047`): the inbox and
//! the choices of the person, as the person sees them, and the record of the file that holds
//! them.

use core::pin::Pin;

use kit_contract::{PersonalData, Wire as _};
use kit_db::{Cause, Context, RowId};
use kit_ids::PartyId;
use serde_json::{Value, json};

use crate::MessageModule;
use crate::fault::Fault;
use crate::queries::{PartOf, PartRemoved, PartReserve, PartStored, PersonalPage, Preferences};

/// Rows of one page, and the most pages: a person with more gets no part from here.
const PAGE: i64 = 200;
const PAGES: usize = 100;

/// The record of the part of one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartFile {
    /// Its reference in the object store.
    pub reference: String,
    /// The store has confirmed it.
    pub stored: bool,
    /// The store has confirmed that it is gone.
    pub removed: bool,
}

/// The row of a request, named by its identifier.
fn row_of(request: &str) -> Option<RowId> {
    let digits: String = request.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).ok()?;
    Some(RowId::new(number.to_be_bytes()))
}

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

    /// Writes down the reference of the part of a request, unless one stands there, and gives
    /// what stands. Nothing if the request is another person's.
    pub async fn part_file(
        &self,
        context: &mut Context,
        request: &str,
        party: PartyId,
        fresh: &str,
    ) -> Option<PartFile> {
        let (request, person) = (row_of(request)?, RowId::new(party.to_bytes()));
        let found = context
            .transaction_boxed::<_, Fault, _>(Cause::operation("message.PersonalPart"), |tx| {
                let fresh = fresh.to_owned();
                Box::pin(async move {
                    tx.run::<PartReserve>((request, person, &*fresh)).await?;
                    Ok(tx.optional::<PartOf>((request,)).await?)
                })
            })
            .await
            .ok()??;
        let (whose, reference, stored, removed) = found;
        (whose == person).then_some(PartFile {
            reference,
            stored,
            removed,
        })
    }

    /// The part of a request whose file may still stand in the store.
    pub async fn part_standing(
        &self,
        context: &mut Context,
        request: &str,
    ) -> Option<Option<String>> {
        let request = row_of(request)?;
        let found = context
            .read_boxed::<_, Fault, _>(|tx| {
                Box::pin(async move { Ok(tx.optional::<PartOf>((request,)).await?) })
            })
            .await
            .ok()?;
        Some(found.filter(|row| !row.3).map(|row| row.1))
    }

    /// Records what the store has confirmed: the file is there, or it is gone.
    pub async fn part_marked(
        &self,
        context: &mut Context,
        request: &str,
        gone: bool,
    ) -> Option<()> {
        let request = row_of(request)?;
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("message.PersonalPart"), |tx| {
                Box::pin(async move {
                    if gone {
                        tx.run::<PartRemoved>((request,)).await?;
                    } else {
                        tx.run::<PartStored>((request,)).await?;
                    }
                    Ok(())
                })
            })
            .await
            .ok()
    }
}
