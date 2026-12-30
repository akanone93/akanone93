// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rows of the trusted persons and what changes them in one transaction.

use core::time::Duration;

use kit_db::{At, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{PartyId, RelationId};
use kit_money::{Currency, Money};

use crate::change::{Given, keep_proof, spend};
use crate::fault::Fault;
use crate::lift::permits_loosening;
use crate::module::{party_of, row};
use crate::ports::Protective;
use crate::ports::ServiceLevel;
use crate::protect::changed;
use crate::queries::{
    AcceptRelation, BumpSend, EndRelation, EnsureChoice, ExpireOwn, InsertRelation, LeaveRelation,
    LockServing, Now, Relation, RelationRow, Relations, ReleaseCovered, Serving, StartRelease,
    StayRelation, StopRelease, TightenRelation,
};
use crate::tell::tell;
use crate::view::coded;
use crate::{
    TrustAlso, TrustError, TrustEvent, TrustRelation, TrustRelationState, TrustTrustedPersonChanged,
};

pub(crate) fn relation_view(found: RelationRow) -> Result<TrustRelation, Fault> {
    let (relation, party, trusted, above, currency, also, state, ends_at, ..) = found;
    let currency = Currency::parse(&currency).map_err(|_| Fault::Damaged("currency"))?;
    Ok(TrustRelation {
        relation_id: relation_of(relation)?,
        party_id: party_of(party)?,
        trusted_party_id: party_of(trusted)?,
        above: Money::new(currency, above),
        also: kinds(&also)?,
        state: coded(TrustRelationState::ALL, TrustRelationState::code, &state)?,
        ends_at: ends_at.map(|at| at.0),
    })
}

pub(crate) fn kinds(also: &[String]) -> Result<Vec<TrustAlso>, Fault> {
    also.iter()
        .map(|word| coded(TrustAlso::ALL, TrustAlso::code, word))
        .collect()
}

fn relation_of(id: RowId) -> Result<RelationId, Fault> {
    RelationId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("relation"))
}

pub(crate) async fn found(tx: &mut Tx<'_>, id: RelationId) -> Result<RelationRow, Fault> {
    let found = tx.optional::<Relation>((row(id.to_bytes()),)).await?;
    found.ok_or_else(Fault::not_found)
}

/// Tells of the present state of a relation and returns it.
pub(crate) async fn told(tx: &mut Tx<'_>, id: RelationId) -> Result<TrustRelation, Fault> {
    let relation = relation_view(found(tx, id).await?)?;
    let event = TrustEvent::TrustedPersonChanged(TrustTrustedPersonChanged {
        relation_id: relation.relation_id,
        party_id: relation.party_id,
        trusted_party_id: relation.trusted_party_id,
        state: relation.state,
    });
    tell(tx, relation.party_id, event).await?;
    Ok(relation)
}

/// `risk` is to learn the protection of this party anew.
pub(crate) async fn mark(tx: &mut Tx<'_>, party: PartyId) -> Result<(), Fault> {
    let id = row(party.to_bytes());
    tx.run::<EnsureChoice>((id,)).await?;
    tx.run::<BumpSend>((&[id],)).await?;
    Ok(())
}

pub(crate) fn one(rows: u64) -> Result<(), Fault> {
    match rows {
        1 => Ok(()),
        _ => Err(Fault::General(GeneralError::ChangedMeanwhile)),
    }
}

async fn now(tx: &mut Tx<'_>) -> Result<At, Fault> {
    let (now,) = tx.optional::<Now>(()).await?.ok_or(Fault::Damaged("now"))?;
    Ok(now)
}

fn seconds(wait: Duration) -> Result<i64, Fault> {
    i64::try_from(wait.as_secs()).map_err(|_| Fault::Damaged("wait"))
}

/// What an invitation or a change of scope asks for.
pub(crate) struct Scope {
    pub(crate) party: PartyId,
    pub(crate) trusted: PartyId,
    pub(crate) above: i64,
    pub(crate) also: Vec<String>,
    pub(crate) relation: Option<RelationId>,
}

pub(crate) async fn invite(
    tx: &mut Tx<'_>,
    scope: &Scope,
    settings: &Protective,
    given: &Given,
) -> Result<RelationId, Fault> {
    let (party, trusted) = (row(scope.party.to_bytes()), row(scope.trusted.to_bytes()));
    let expired = tx.all::<ExpireOwn>((party,)).await?;
    crate::push::told(tx, &expired, TrustRelationState::Ended).await?;
    let rows = tx.all::<Relations>((party,)).await?;
    let live = rows.iter().filter(|r| r.6 != "ended");
    let again = live.clone().any(|r| r.2 == trusted);
    tx.optional::<LockServing>((trusted,)).await?;
    let serves = tx.optional::<Serving>((trusted,)).await?;
    let full = serves.is_none_or(|(count,)| count >= i64::from(settings.trusted_for));
    if live.count() >= 2 || again || full {
        return Err(TrustError::TrustedNotPossible.into());
    }
    spend(tx, given, "trusted_person").await?;
    let params = (
        party,
        trusted,
        scope.above,
        settings.currency.code(),
        &scope.also[..],
    );
    let (id,) = tx
        .optional::<InsertRelation>(params)
        .await?
        .ok_or(Fault::Damaged("relation"))?;
    relation_of(id)
}

/// A stricter scope acts at once; a looser one waits while the old one stays.
pub(crate) async fn rescope(
    tx: &mut Tx<'_>,
    scope: &Scope,
    relation: RelationId,
    (settings, level): (&Protective, Option<ServiceLevel>),
    given: &Given,
) -> Result<bool, Fault> {
    let old = found(tx, relation).await?;
    let party = row(scope.party.to_bytes());
    if old.1 != party {
        return Err(Fault::not_found());
    }
    if old.6 == "leaving" {
        return Err(TrustError::LooseningWaits.into());
    }
    if old.6 != "active"
        || old.2 != row(scope.trusted.to_bytes())
        || old.4 != settings.currency.code()
    {
        return Err(TrustError::TrustedNotPossible.into());
    }
    spend(tx, given, "trusted_person").await?;
    let id = row(relation.to_bytes());
    let stricter = scope.above <= old.3 && old.5.iter().all(|k| scope.also.contains(k));
    if stricter {
        one(tx
            .run::<TightenRelation>((id, scope.above, &scope.also[..]))
            .await?)?;
        let at = now(tx).await?;
        let event = changed(scope.party, "trusted_person", true, at)?;
        tell(tx, scope.party, event).await?;
        mark(tx, scope.party).await?;
    } else {
        // The whole change is taken back with this refusal.
        permits_loosening(level)?;
        keep_proof(tx, party, "trusted_person", given).await?;
        let wait = seconds(settings.loosen_wait)?;
        let next = (id, wait, Some(scope.above), Some(&scope.also[..]));
        let (from,) = tx
            .optional::<LeaveRelation>(next)
            .await?
            .ok_or(Fault::General(GeneralError::ChangedMeanwhile))?;
        let event = changed(scope.party, "trusted_person", false, from)?;
        tell(tx, scope.party, event).await?;
    }
    Ok(stricter)
}

/// Removing a trusted person, or releasing the scope of one who resigned, waits.
pub(crate) async fn remove(
    tx: &mut Tx<'_>,
    party: PartyId,
    relation: RelationId,
    wait: Duration,
    given: &Given,
) -> Result<(), Fault> {
    let old = found(tx, relation).await?;
    let id = row(relation.to_bytes());
    spend(tx, given, "trusted_removal").await?;
    let from = match (old.6.as_str(), old.8, old.9) {
        ("invited", ..) => {
            return one(tx.run::<EndRelation>((id, "invited", "withdrawn")).await?);
        }
        ("active", ..) => {
            let (from,) = tx
                .optional::<LeaveRelation>((id, seconds(wait)?, None, None))
                .await?
                .ok_or(Fault::General(GeneralError::ChangedMeanwhile))?;
            from
        }
        ("ended", true, false) => {
            one(tx.run::<StartRelease>((id, seconds(wait)?)).await?)?;
            now(tx).await?.later(wait)
        }
        ("leaving", ..) | ("ended", true, true) => return Err(TrustError::LooseningWaits.into()),
        _ => return Err(TrustError::TrustedNotPossible.into()),
    };
    keep_proof(tx, row(party.to_bytes()), "trusted_person", given).await?;
    tell(tx, party, changed(party, "trusted_person", false, from)?).await
}

/// Takes back a removal that waits.
pub(crate) async fn stay(
    tx: &mut Tx<'_>,
    relation: RelationId,
    given: &Given,
) -> Result<(), Fault> {
    let old = found(tx, relation).await?;
    let id = row(relation.to_bytes());
    spend(tx, given, "trusted_removal").await?;
    let rows = match (old.6.as_str(), old.8) {
        ("leaving", _) => tx.run::<StayRelation>((id,)).await?,
        ("ended", true) => tx.run::<StopRelease>((id,)).await?,
        _ => 0,
    };
    if rows != 1 {
        return Err(TrustError::TrustedNotPossible.into());
    }
    Ok(())
}

pub(crate) async fn accept(
    tx: &mut Tx<'_>,
    relation: RelationId,
    settings: &Protective,
    given: &Given,
) -> Result<(), Fault> {
    let old = found(tx, relation).await?;
    let id = row(relation.to_bytes());
    if old.6 != "invited" || old.10 {
        return Err(TrustError::TrustedNotPossible.into());
    }
    tx.optional::<LockServing>((old.2,)).await?;
    let serves = tx.optional::<Serving>((old.2,)).await?;
    if serves.is_none_or(|(count,)| count >= i64::from(settings.trusted_for)) {
        return Err(TrustError::TrustedNotPossible.into());
    }
    spend(tx, given, "invitation").await?;
    one(tx
        .run::<AcceptRelation>((id, i16::from(settings.trusted_for)))
        .await?)?;
    // A new trusted person replaces the held scope only where it asks no less.
    tx.run::<ReleaseCovered>((old.1, &old.4, old.3, &old.5[..]))
        .await?;
    mark(tx, party_of(old.1)?).await
}
