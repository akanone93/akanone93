// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed lists that every part copies (STF-020). The version only rises.
//!
//! An entry carries the content that was signed and its signatures. The keys of persons are not
//! published: the requests that add them carry no signatures of the administrators, and a list
//! with unsigned entries must not exist.

use kit_flow::{Boundary, Moment};
use std::sync::Arc;

use kit_db::{Cause, Context, RowId, Tx};

use crate::common::codes;
use crate::fault::Fault;
use crate::module::Core;
use crate::queries::{ListEntries, ListVersion};
use crate::rights::assignment_view;
use crate::views::signatures;
use crate::webauthn::encode;
use crate::{
    GetListsRequest, GetListsResponse, Outside, StaffAssignmentEntry, WatchListsRequest,
    WatchListsResponse,
};
use kit_contract::Base64;
use kit_request::list_text;

async fn entries(tx: &mut Tx<'_>, after: i64) -> Result<(u64, Vec<StaffAssignmentEntry>), Fault> {
    // The number is read first: a change that happens between is then asked for again.
    let version = tx.optional::<ListVersion>(()).await?;
    let (version,) = version.ok_or(Fault::Damaged)?;
    let rows = tx.all::<ListEntries>((after,)).await?;
    // A cut list would keep an ended right alive at its reader.
    if rows.len() > 100_000 {
        return Err(Fault::Damaged);
    }
    let ids: Vec<RowId> = rows.iter().map(|row| row.0).collect();
    let all = signatures(tx, &ids).await?;
    let found = rows.into_iter().map(|row| {
        let (
            entry,
            person,
            role,
            units,
            places,
            step,
            currency,
            from,
            until,
            ended,
            rights,
            content,
        ) = row;
        let own = all.iter().filter(|(change, _)| *change == entry);
        let shown = (
            entry, person, role, units, places, step, currency, from, until, ended,
        );
        Ok::<_, Fault>(StaffAssignmentEntry {
            assignment: assignment_view(shown)?,
            rights: codes(&rights)?,
            content: encode(&content).ok_or(Fault::Damaged)?,
            signatures: own
                .map(|(_, signature)| signature.evidence.clone())
                .collect(),
        })
    });
    let version = u64::try_from(version).map_err(|_| Fault::Damaged)?;
    Ok((version, found.collect::<Result<_, _>>()?))
}

impl<O: Outside + 'static> Core<O> {
    async fn lists(
        &self,
        ctx: &mut Context,
        after: u64,
    ) -> Result<(u64, Vec<StaffAssignmentEntry>), Fault> {
        let after = i64::try_from(after).map_err(|_| Fault::invalid("after_version"))?;
        self.boundaries.step_boundary(Boundary::new(
            "staff.lists",
            "lists 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("staff.GetLists"), move |tx| {
            Box::pin(entries(tx, after))
        })
        .await
    }

    pub(crate) async fn get_lists(
        self: Arc<Self>,
        ctx: &mut Context,
        _: &kit_contract::Admitted<crate::op::GetLists>,
        _: GetListsRequest,
    ) -> Result<GetListsResponse, Fault> {
        let (version, assignments) = self.lists(ctx, 0).await?;
        Ok(GetListsResponse {
            version,
            keys: Vec::new(),
            assignments,
            as_of: self.clock.now(),
        })
    }

    pub(crate) async fn watch_lists(
        self: Arc<Self>,
        ctx: &mut Context,
        _: &kit_contract::Admitted<crate::op::WatchLists>,
        request: WatchListsRequest,
    ) -> Result<WatchListsResponse, Fault> {
        if let Some(from) = request.lists_from {
            return self.kept(ctx, from).await;
        }
        let (version, assignments) = self.lists(ctx, request.after_version).await?;
        Ok(WatchListsResponse {
            version,
            keys: Vec::new(),
            assignments,
            as_of: self.clock.now(),
            lists: Vec::new(),
        })
    }

    /// The signed lists alone, as the job of a part fetches them.
    async fn kept(&self, ctx: &mut Context, from: u64) -> Result<WatchListsResponse, Fault> {
        let from = i64::try_from(from).map_err(|_| Fault::invalid("lists_from"))?;
        let found = crate::end_lists::lists_from(ctx, from).await;
        let found = found.map_err(|_| Fault::Damaged)?;
        let lists = found.iter().map(|list| Base64::parse(&list_text(list)));
        Ok(WatchListsResponse {
            version: 0,
            keys: Vec::new(),
            assignments: Vec::new(),
            as_of: self.clock.now(),
            lists: lists
                .collect::<Result<_, _>>()
                .map_err(|_| Fault::Damaged)?,
        })
    }
}
