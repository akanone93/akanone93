// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed lists that every part copies (STF-020). The version only rises.
//!
//! An entry carries the content that was signed and its signatures. Keys of persons are not
//! published as entries that give: the requests that add them carry no signatures of the
//! administrators. A key that has ended is named, which only takes away.

use kit_flow::{Boundaries, Boundary, Moment};
use std::sync::Arc;

use kit_db::{Cause, Context, RowId, Tx};

use crate::common::{codes, staff_id};
use crate::fault::Fault;
use crate::module::Core;
use crate::queries::{EndedKeys, ListEntries, ListVersion};
use crate::rights::assignment_view;
use crate::views::signatures;
use crate::webauthn::encode;
use crate::{
    GetListsRequest, GetListsResponse, Outside, StaffAssignmentEntry, StaffKeyEntry,
    WatchListsRequest, WatchListsResponse,
};
use kit_contract::{Base64, Code, Wire as _};
use kit_ids::{CalendarDate, Clock as _};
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
            unit,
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
            unit: Code::parse(&unit).map_err(|_| Fault::Damaged)?,
        })
    });
    let version = u64::try_from(version).map_err(|_| Fault::Damaged)?;
    Ok((version, found.collect::<Result<_, _>>()?))
}

/// The keys that have ended.
async fn ended(tx: &mut Tx<'_>) -> Result<Vec<StaffKeyEntry>, Fault> {
    let rows = tx.all::<EndedKeys>(()).await?;
    if rows.len() > 100_000 {
        return Err(Fault::Damaged);
    }
    let day = CalendarDate::parse("1970-01-01").map_err(|_| Fault::Damaged)?;
    let found = rows.into_iter().map(|(person, credential, public)| {
        Ok(StaffKeyEntry {
            person_id: staff_id(person)?,
            credential_id: encode(&credential).ok_or(Fault::Damaged)?,
            public_key: encode(&public).ok_or(Fault::Damaged)?,
            rights: Vec::new(),
            from: day,
            until: None,
            ended: true,
            content: encode(&[]).ok_or(Fault::Damaged)?,
            signatures: Vec::new(),
        })
    });
    found.collect()
}

/// What `staff.WatchLists` answers from the first number on, for the program that holds the
/// module and gives its lists to itself.
pub async fn rights_answer(ctx: &mut Context) -> Option<Vec<u8>> {
    let now = kit_ids::SystemClock.now();
    let found = all_lists(ctx, now).await.ok()?;
    Some(found.write().to_string().into_bytes())
}

async fn all_lists(ctx: &mut Context, now: kit_ids::Instant) -> Result<WatchListsResponse, Fault> {
    let cause = Cause::operation("staff.GetLists");
    Boundaries::default().step_boundary(Boundary::new(
        "staff.lists",
        "lists own",
        Moment::BeforeChange,
    ));
    let ((version, assignments), keys) = ctx
        .transaction_boxed(cause, |tx| {
            Box::pin(async move { Ok::<_, Fault>((entries(tx, 0).await?, ended(tx).await?)) })
        })
        .await?;
    Ok(WatchListsResponse {
        version,
        keys,
        assignments,
        as_of: now,
        lists: Vec::new(),
    })
}

impl<O: Outside + 'static> Core<O> {
    async fn lists(
        &self,
        ctx: &mut Context,
        after: u64,
    ) -> Result<(u64, Vec<StaffAssignmentEntry>, Vec<StaffKeyEntry>), Fault> {
        let after = i64::try_from(after).map_err(|_| Fault::invalid("after_version"))?;
        self.boundaries.step_boundary(Boundary::new(
            "staff.lists",
            "lists 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("staff.GetLists"), move |tx| {
            Box::pin(async move {
                let (version, assignments) = entries(tx, after).await?;
                Ok::<_, Fault>((version, assignments, ended(tx).await?))
            })
        })
        .await
    }

    pub(crate) async fn get_lists(
        self: Arc<Self>,
        ctx: &mut Context,
        _: &kit_contract::Admitted<crate::op::GetLists>,
        _: GetListsRequest,
    ) -> Result<GetListsResponse, Fault> {
        let (version, assignments, keys) = self.lists(ctx, 0).await?;
        Ok(GetListsResponse {
            version,
            keys,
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
        let (version, assignments, keys) = self.lists(ctx, request.after_version).await?;
        Ok(WatchListsResponse {
            version,
            keys,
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
