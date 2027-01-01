// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Hands the protections to `risk` until it holds them, and lets looser choices act when their
//! time has come.

use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, DeviceId, PartyId, SessionId};
use kit_money::{Currency, Money};
use tokio::time::timeout;

use crate::fault::Fault;
use crate::module::{TrustModule, party_of, row};
use crate::ports::{ChangeProof, Ports, ProtectionOrder};
use crate::protect::{changed, chosen};
use crate::queries::{
    BumpSend, DueChoices, DueInvitations, DueLeaving, DueReleases, EnsureChoices, FollowRelations,
    Ids, LatestProofs, MarkSent, PostponeSend, Relations, Unsent,
};
use crate::relations::kinds;
use crate::sweep::{PAGE_SIZE, SweepFailed};
use crate::tell::tell;
use crate::{TrustAlso, TrustEvent, TrustRelationState, TrustTrustedPersonChanged};

const PUSH: &str = "trust.PushProtection";
const DUE: &str = "trust.RunDue";

/// The strictest of all scopes: the lowest amount and every kind.
async fn scope(
    tx: &mut Tx<'_>,
    party: PartyId,
) -> Result<(Option<PartyId>, Option<Money>, Vec<TrustAlso>), Fault> {
    let rows = tx.all::<Relations>((row(party.to_bytes()),)).await?;
    let mut held = rows
        .into_iter()
        .filter(|r| matches!(r.6.as_str(), "active" | "leaving") || r.8)
        .collect::<Vec<_>>();
    // One who can still confirm comes first.
    held.sort_by_key(|r| r.8);
    let trusted = held.first().map(|r| party_of(r.2)).transpose()?;
    let above = held.iter().map(|r| (r.3, &r.4)).min();
    let above = above
        .map(|(minor, currency)| {
            let currency = Currency::parse(currency).map_err(|_| Fault::Damaged("currency"))?;
            Ok::<_, Fault>(Money::new(currency, minor))
        })
        .transpose()?;
    let mut also: Vec<String> = held.into_iter().flat_map(|r| r.5).collect();
    also.sort_unstable();
    also.dedup();
    Ok((trusted, above, kinds(&also)?))
}

async fn proofs(tx: &mut Tx<'_>, party: PartyId) -> Result<Vec<ChangeProof>, Fault> {
    let bad = |_| Fault::Damaged("proof");
    let rows = tx.all::<LatestProofs>((row(party.to_bytes()),)).await?;
    rows.into_iter()
        .map(|(approval, content, request, device, session)| {
            Ok(ChangeProof {
                approval: ApprovalId::from_bytes(*approval.as_bytes()).map_err(bad)?,
                content,
                request,
                device: device
                    .map(|d| DeviceId::from_bytes(*d.as_bytes()))
                    .transpose()
                    .map_err(bad)?,
                session: SessionId::from_bytes(*session.as_bytes()).map_err(bad)?,
            })
        })
        .collect()
}

/// What is to be sent, with its number, where something is.
async fn order(tx: &mut Tx<'_>, party: PartyId) -> Result<Option<(i64, ProtectionOrder)>, Fault> {
    let chosen = chosen(tx, party).await?;
    let (version, sent) = chosen.send;
    if version <= sent {
        return Ok(None);
    }
    let (trusted, above, also) = scope(tx, party).await?;
    let wait = u64::try_from(chosen.now.wait).map_err(|_| Fault::Damaged("wait"))?;
    let order = ProtectionOrder {
        version: u64::try_from(version).map_err(|_| Fault::Damaged("version"))?,
        party,
        trusted,
        above,
        also,
        first_payment: chosen.now.first,
        wait: (wait > 0).then(|| core::time::Duration::from_secs(wait)),
        proofs: proofs(tx, party).await?,
    };
    Ok(Some((version, order)))
}

pub(crate) async fn told(
    tx: &mut Tx<'_>,
    rows: &[Ids],
    state: TrustRelationState,
) -> Result<(), Fault> {
    let bad = |_| Fault::Damaged("relation");
    for (relation, party, trusted) in rows {
        let party = party_of(*party)?;
        let event = TrustEvent::TrustedPersonChanged(TrustTrustedPersonChanged {
            relation_id: kit_ids::RelationId::from_bytes(*relation.as_bytes()).map_err(bad)?,
            party_id: party,
            trusted_party_id: party_of(*trusted)?,
            state,
        });
        tell(tx, party, event).await?;
    }
    Ok(())
}

/// Everything whose time has come, at most a page of each.
async fn due(tx: &mut Tx<'_>) -> Result<usize, Fault> {
    let choices = tx.take::<DueChoices>((PAGE_SIZE,)).await?;
    for (party, at) in &choices {
        let party = party_of(*party)?;
        tell(tx, party, changed(party, "first_payment", false, *at)?).await?;
    }
    let ended = tx.take::<DueLeaving>((PAGE_SIZE,)).await?;
    let ids: Vec<RowId> = ended.iter().map(|r| r.0).collect();
    let followed = tx.all::<FollowRelations>((&ids[..],)).await?;
    let released = tx.take::<DueReleases>((PAGE_SIZE,)).await?;
    let expired = tx.take::<DueInvitations>((PAGE_SIZE,)).await?;
    told(tx, &ended, TrustRelationState::Ended).await?;
    told(tx, &followed, TrustRelationState::Active).await?;
    told(tx, &expired, TrustRelationState::Ended).await?;
    let changed: Vec<RowId> = choices
        .iter()
        .map(|c| c.0)
        .chain(ended.iter().chain(&released).map(|r| r.1))
        .collect();
    tx.run::<EnsureChoices>((&changed[..],)).await?;
    tx.run::<BumpSend>((&changed[..],)).await?;
    Ok(changed.len().saturating_add(expired.len()))
}

impl<P: Ports> TrustModule<P> {
    /// Sends the protection of a party where `risk` has not got it: true when nothing is left.
    pub(crate) async fn push(&self, ctx: &mut Context, party: PartyId) -> Result<bool, Fault> {
        self.boundaries
            .step_boundary(Boundary::new("trust.push", "push 1", Moment::BeforeChange));
        let found = ctx
            .transaction_boxed(Cause::operation(PUSH), |tx| {
                Box::pin(async move { order(tx, party).await })
            })
            .await?;
        let Some((version, order)) = found else {
            return Ok(true);
        };
        self.boundaries
            .step_boundary(Boundary::new("trust.push", "push 2", Moment::BeforeSending));
        let held = timeout(self.timing.step, self.ports.protect(&order)).await;
        let held = held.ok().flatten() == Some(true);
        let id = row(party.to_bytes());
        self.boundaries
            .step_boundary(Boundary::new("trust.push", "push 3", Moment::BeforeStoring));
        ctx.transaction_boxed(Cause::operation(PUSH), |tx| {
            Box::pin(async move {
                if held {
                    tx.run::<MarkSent>((id, version)).await?;
                } else {
                    tx.run::<PostponeSend>((id,)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(held)
    }

    /// Lets due changes act and repeats what `risk` has not taken.
    pub(crate) async fn run_protections(&self, ctx: &mut Context) -> Result<usize, SweepFailed> {
        self.boundaries.step_boundary(Boundary::new(
            "trust.push",
            "run_protections 1",
            Moment::BeforeChange,
        ));
        let acted = ctx
            .transaction_boxed(Cause::operation(DUE), |tx| {
                Box::pin(async move { due(tx).await })
            })
            .await
            .map_err(|_: Fault| SweepFailed)?;
        let waiting = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let waiting = rx.all::<Unsent>((PAGE_SIZE,)).await;
                    waiting.map_err(Fault::from)
                })
            })
            .await
            .map_err(|_| SweepFailed)?;
        for (party,) in &waiting {
            let party = party_of(*party).map_err(|_| SweepFailed)?;
            self.push(ctx, party).await.map_err(|_| SweepFailed)?;
        }
        Ok(acted.saturating_add(waiting.len()))
    }
}
