// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The history of fields, for staff with the permission (PTY-052). Old values are masked,
//! and those of identity fields are not opened at all.

use kit_contract::{Caller, EntityRef, Principal, Token};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, PartyId};

use crate::module::row;
use crate::queries::{LogReading, ReadHistory};
use crate::reading::{Opened, code, mask, personal};
use crate::seal::unseal;
use crate::{Fault, GetHistoryRequest, GetHistoryResponse, Parties, PartyError, PartyHistoryEntry};

/// Fields whose old value is opened and then masked word by word.
const NAMES: [&str; 4] = ["names", "preferred_name", "legal_name", "trade_name"];
/// Fields that say nothing about a person alone.
const PLAIN: [&str; 1] = ["language"];

fn old_value(opened: &Opened, field: &str, sealed: &[u8]) -> Result<String, Fault> {
    let names = NAMES.contains(&field);
    if !names && !PLAIN.contains(&field) {
        return Ok("••••".to_owned());
    }
    let place = format!("history.{field}");
    let text = unseal(&opened.protected, opened.party, &place, sealed)?;
    Ok(if names {
        text.split_whitespace()
            .map(mask)
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        text
    })
}

impl Parties {
    /// Changes of fields, the newest first.
    ///
    /// # Errors
    /// `WLT-1300` for an unknown party, and for every caller but staff.
    pub(crate) async fn history_in(
        &self,
        ctx: &mut Context,
        caller: &Principal,
        request: &GetHistoryRequest,
    ) -> Result<GetHistoryResponse, Fault> {
        if caller.caller() != Caller::Staff {
            return Err(PartyError::PartyNotFound.into());
        }
        let size = i64::from(request.page_size.clamp(1, 100));
        let before = match &request.page_token {
            Some(token) => {
                let number = token
                    .as_str()
                    .strip_prefix('p')
                    .and_then(|n| n.parse().ok());
                number.ok_or(Fault::field("page_token"))?
            }
            None => i64::MAX,
        };
        let principal = caller.name();
        let boundary = Boundary::new("party.HistoryIn", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("party.GetHistory"), |tx| {
            let principal = &principal;
            Box::pin(async move {
                let party = self.survivor(tx, request.party_id).await?;
                let fields = ["history".to_owned()];
                let ids = [row(party)];
                let params = (
                    &ids[..],
                    "party.GetHistory",
                    &**principal,
                    None,
                    "history",
                    &fields[..],
                );
                tx.optional::<LogReading>(params).await?;
                self.page(tx, party, request, before, size).await
            })
        })
        .await
    }

    async fn page(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        request: &GetHistoryRequest,
        before: i64,
        size: i64,
    ) -> Result<GetHistoryResponse, Fault> {
        let opened = self.opened(tx, party).await?;
        let field = request.field.as_ref().map(kit_contract::Code::as_str);
        let params = (row(party), field, before, size);
        let rows = tx.all::<ReadHistory>(params).await?;
        let full = i64::try_from(rows.len()).is_ok_and(|n| n == size);
        let last = rows.last().map(|r| r.0);
        let mut entries = Vec::new();
        for (_, field, old, source, actor, at, evidence) in rows {
            let old = old
                .map(|v| old_value(&opened, &field, &v))
                .transpose()?
                .map(personal);
            let evidence = evidence
                .map(|v| unseal(&opened.protected, party, "history.evidence", &v))
                .transpose()?;
            // A module is no party and no member of staff: the institution stands for it,
            // and the source says which module it was.
            let person = EntityRef::parse(&actor).ok();
            let source = source.unwrap_or_else(|| match &person {
                Some(_) => "person".to_owned(),
                None => actor.clone(),
            });
            let actor = match person {
                Some(actor) => actor,
                None => EntityRef::parse(&self.settings.institution)
                    .map_err(|_| Fault::Damaged("institution"))?,
            };
            entries.push(PartyHistoryEntry {
                field: code(&field)?,
                old_value: old,
                source: code(&source)?,
                evidence: evidence
                    .iter()
                    .flat_map(|e| e.lines())
                    .map(|e| personal(e.to_owned()))
                    .collect(),
                actor,
                at: Instant::parse(&at).map_err(|_| Fault::Damaged("time"))?,
            });
        }
        let next = last
            .filter(|_| full)
            .map(|seq| Token::parse(&format!("p{seq}")).map_err(|_| Fault::Damaged("token")))
            .transpose()?;
        Ok(GetHistoryResponse {
            entries,
            next_page_token: next,
            as_of: self.clock.now(),
        })
    }
}
