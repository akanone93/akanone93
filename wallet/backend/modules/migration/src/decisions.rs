// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Staff decide matches (MIG-021..023); old codes are translated (MIG-034).

use kit_contract::{Admitted, Code, Declared, EntityRef, UuidText};
use kit_db::{Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::PartyId;
use serde_json::{Value, json};

use crate::common::{Run, caller, locked, made, page, row_of, run_id, tell, token, uuid};
use crate::exceptions::match_item;
use crate::fault::{DAMAGED, Fault};
use crate::module::MigrationModule;
use crate::once::Once;
use crate::queries::{
    Decide, ListMatches, MatchRow, MatchView, OldCode, PartyTaken, ReopenItem, WithdrawItem,
};
use crate::{
    DecideMatchRequest, DecideMatchResponse, LinkPartyRequest, LinkPartyResponse,
    ListMatchesRequest, ListMatchesResponse, MigrationError, MigrationEvent, MigrationMatch,
    MigrationPartyLinked, ResolveOldCodeRequest, ResolveOldCodeResponse, op,
};

/// An open match under the lock of its run.
struct Match {
    run_row: RowId,
    run: Run,
    state: String,
    candidates: String,
    attributes: String,
}

/// A decision is possible before the approval only, so before any movement used a link.
async fn locked_match(tx: &mut Tx<'_>, id: RowId) -> Result<Match, Fault> {
    let missing = Fault::General(GeneralError::NotFound);
    let (run_row, ..) = tx.optional::<MatchRow>((id,)).await?.ok_or(missing)?;
    let run = locked(tx, run_row).await?;
    run.require(&["checked", "trial"])?;
    let (_, generation, state, candidates, attributes, _) =
        tx.optional::<MatchRow>((id,)).await?.ok_or(DAMAGED)?;
    if generation != run.generation {
        return Err(Fault::General(GeneralError::ChangedMeanwhile));
    }
    Ok(Match {
        run_row,
        run,
        state,
        candidates,
        attributes,
    })
}

fn assemble(run: RowId, text: &str) -> Result<MigrationMatch, Fault> {
    let mut value: Value = serde_json::from_str(text).map_err(|_| DAMAGED)?;
    let fields = value.as_object_mut().ok_or(DAMAGED)?;
    fields.insert("runId".into(), run_id(run)?.to_string().into());
    made(&value)
}

async fn shown(tx: &mut Tx<'_>, id: RowId) -> Result<MigrationMatch, Fault> {
    let (run, text) = tx.optional::<MatchView>((id,)).await?.ok_or(DAMAGED)?;
    assemble(run, &text)
}

impl MigrationModule {
    fn once_of<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        request: &impl kit_contract::Wire,
    ) -> Result<Once, Fault> {
        Once::of(&self.keys, admitted, request, 0)
    }

    /// Links a person of a file to a party, with a second person (MIG-023).
    pub(crate) async fn link(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::LinkParty>,
        request: LinkPartyRequest,
    ) -> Result<LinkPartyResponse, Fault> {
        let once = self.once_of(admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let id = uuid(&request.match_id)?;
        let found = locked_match(tx, id).await?;
        let party: PartyId = request.party_id;
        let text = party.to_string();
        if found.state != "open" {
            return Err(Fault::Own(MigrationError::RunState));
        }
        if !found.candidates.split(',').any(|c| c == text) {
            return Err(Fault::invalid("partyId"));
        }
        // MIG-022: one party is not given to two lines.
        let params = (found.run_row, found.run.generation, &*text);
        if tx.optional::<PartyTaken>(params).await? != Some((false,)) {
            return Err(Fault::Own(MigrationError::RunState));
        }
        let by = caller(admitted);
        tx.run::<Decide>((id, "linked", Some(&text), Some(&by)))
            .await?;
        tx.run::<WithdrawItem>((&*match_item(id)?,)).await?;
        let run_id = run_id(found.run_row)?;
        let event = MigrationPartyLinked {
            run_id,
            party_id: party,
        };
        tell(tx, &found.run, run_id, MigrationEvent::PartyLinked(event)).await?;
        let answer = LinkPartyResponse {
            r#match: shown(tx, id).await?,
        };
        once.keep(tx, answer).await
    }

    /// `reject`, `create` a new party, or `unlink` a link that was not yet used.
    pub(crate) async fn decide(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DecideMatch>,
        request: DecideMatchRequest,
    ) -> Result<DecideMatchResponse, Fault> {
        let once = self.once_of(admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let id = uuid(&request.match_id)?;
        let found = locked_match(tx, id).await?;
        // The same identity number twice would be one person with two records.
        let known = found.attributes.split(',').any(|a| a == "identity_number");
        let (from, to) = match request.decision.as_str() {
            "reject" => ("open", "rejected"),
            "create" if !known => ("open", "create"),
            "unlink" => ("linked", "open"),
            _ => return Err(Fault::invalid("decision")),
        };
        if found.state != from {
            return Err(Fault::Own(MigrationError::RunState));
        }
        let by = caller(admitted);
        tx.run::<Decide>((id, to, None, Some(&by))).await?;
        // A match that is open again waits for staff again.
        let item = match_item(id)?;
        if request.decision.as_str() == "unlink" {
            tx.run::<ReopenItem>((&*item,)).await?;
        } else {
            tx.run::<WithdrawItem>((&*item,)).await?;
        }
        let answer = DecideMatchResponse {
            r#match: shown(tx, id).await?,
        };
        once.keep(tx, answer).await
    }
}

pub(crate) async fn list(
    ctx: &mut Context,
    request: ListMatchesRequest,
) -> Result<ListMatchesResponse, Fault> {
    let (run, size) = (row_of(request.run_id), page(request.page_size));
    let after = match &request.cursor {
        Some(cursor) => {
            Some(crate::secrets::uuid_row(cursor.as_str()).ok_or(Fault::invalid("cursor"))?)
        }
        None => None,
    };
    let rows = ctx
        .read_boxed(|rx| {
            Box::pin(
                async move { Ok::<_, Fault>(rx.all::<ListMatches>((run, after, size)).await?) },
            )
        })
        .await?;
    let full = i64::try_from(rows.len()).is_ok_and(|n| n == size);
    let next_cursor = match rows.last() {
        Some((last, _)) if full => {
            let id: UuidText = crate::common::uuid_text(*last)?;
            Some(token(id.as_str())?)
        }
        _ => None,
    };
    let matches = rows
        .iter()
        .map(|(_, text)| assemble(run, text))
        .collect::<Result<_, _>>()?;
    Ok(ListMatchesResponse {
        matches,
        next_cursor,
    })
}

impl MigrationModule {
    /// The new till of a printed code, until it expires.
    pub(crate) async fn old_code(
        &self,
        ctx: &mut Context,
        request: ResolveOldCodeRequest,
    ) -> Result<ResolveOldCodeResponse, Fault> {
        let hash = self
            .keys
            .mark("old_code", &[request.old_code.as_str().as_bytes()]);
        let row = ctx
            .read_boxed(|rx| {
                let hash = &hash;
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<OldCode>((&hash[..],)).await?) })
            })
            .await?;
        let unknown = Fault::Own(MigrationError::OldCodeUnknown);
        let (merchant, till, until) = row.ok_or(unknown)?;
        let mut answer: ResolveOldCodeResponse = made(&json!({
            "merchantId": merchant, "till": till, "validUntil": until.0.to_string()}))?;
        answer.merchant_id = EntityRef::parse(&merchant).map_err(|_| DAMAGED)?;
        answer.till = Code::parse(&till).map_err(|_| DAMAGED)?;
        Ok(answer)
    }
}
