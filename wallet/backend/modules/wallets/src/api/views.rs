// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Wallets, holders, restrictions and balances as the interface shows them.

use kit_contract::{Code, EntityRef, Token};
use kit_db::{RowId, Tx};
use kit_ids::{BusinessDate, HoldId, Instant, PartyId, RelationId, WalletId};
use kit_money::{Currency, Money};

use crate::moved::uuid_text;
use crate::queries::{Holders, OneRestriction, Restrictions, StateOf, Views};
use crate::{
    Fault, Wallet, WalletBalance, WalletHold, WalletHoldReason, WalletHolder, WalletHolderRight,
    WalletHolderState, WalletKind, WalletPurpose, WalletRestriction, WalletRestrictionSide,
    WalletRestrictionSource, WalletRestrictionState, WalletSides, WalletSigning, WalletState,
    Wallets,
};

const fn damaged(what: &'static str) -> Fault {
    Fault::Damaged(what)
}

fn at(millis: i64) -> Result<Instant, Fault> {
    Instant::from_unix_millis(millis).map_err(|_| damaged("time"))
}

fn wallet_id(row: &RowId) -> Result<WalletId, Fault> {
    WalletId::from_bytes(*row.as_bytes()).map_err(|_| damaged("id"))
}

fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| damaged("code"))
}

fn token(text: &str) -> Result<Token, Fault> {
    Token::parse(text).map_err(|_| damaged("token"))
}

/// A row of `wallet.restriction`.
type Stored = (
    RowId,
    RowId,
    String,
    String,
    Option<i64>,
    Option<i64>,
    String,
    String,
    Option<String>,
    i64,
    Option<i64>,
    Option<String>,
    String,
    String,
);

/// A restriction and who has set it.
pub(super) struct Found {
    pub(super) shown: WalletRestriction,
    pub(super) source: WalletRestrictionSource,
    pub(super) set_by: String,
}

fn restriction(row: Stored, currency: Currency) -> Result<Found, Fault> {
    let (id, wallet, source, side, amount, collected, reason, class, order, starts, ends, ..) =
        row.clone();
    let (.., review, state, set_by) = row;
    let source = WalletRestrictionSource::of(&source).ok_or_else(|| damaged("source"))?;
    let money = |units: Option<i64>| units.map(|units| Money::new(currency, units));
    let review = review.map(|day| BusinessDate::parse(&day).map_err(|_| damaged("date")));
    let shown = WalletRestriction {
        id: uuid_text(&id)?,
        wallet_id: wallet_id(&wallet)?,
        source: Some(source),
        side: WalletRestrictionSide::of(&side).ok_or_else(|| damaged("side"))?,
        amount: money(amount),
        collected: money(collected),
        reason_code: Some(code(&reason)?),
        reason_class: code(&class)?,
        order_ref: order.as_deref().map(code).transpose()?,
        starts_at: at(starts)?,
        ends_at: ends.map(at).transpose()?,
        review_on: review.transpose()?,
        state: WalletRestrictionState::of(&state).ok_or_else(|| damaged("state"))?,
    };
    Ok(Found {
        shown,
        source,
        set_by,
    })
}

/// What a customer may know of a restriction: its side and class, never the case (`WAL-035`).
pub(super) fn quiet(restriction: WalletRestriction) -> WalletRestriction {
    WalletRestriction {
        source: None,
        reason_code: None,
        order_ref: None,
        review_on: None,
        ..restriction
    }
}

impl Wallets {
    /// These wallets as they are shown, oldest first, with one statement.
    pub(super) async fn views(&self, tx: &mut Tx<'_>, ids: &[RowId]) -> Result<Vec<Wallet>, Fault> {
        let rows = tx.all::<Views>((ids,)).await?;
        let mut all = Vec::with_capacity(rows.len());
        for row in rows {
            let (id, kind, purpose, owner, currency, number, state, signing, opened, ..) =
                row.clone();
            let (.., activated, closed, etag, outgoing, incoming, dormant) = row;
            let sides = match (outgoing, incoming) {
                (true, true) => WalletSides::Both,
                (true, false) => WalletSides::Outgoing,
                (false, true) => WalletSides::Incoming,
                (false, false) => WalletSides::None,
            };
            let state = WalletState::of(&state).ok_or_else(|| damaged("state"))?;
            let state = if state == WalletState::Active && sides != WalletSides::None {
                WalletState::Restricted
            } else {
                state
            };
            let state = if dormant.is_some() && state != WalletState::Closed {
                WalletState::Dormant
            } else {
                state
            };
            let dormant_on = dormant
                .map(|day| BusinessDate::parse(&day).map_err(|_| damaged("day")))
                .transpose()?;
            let purpose = WalletPurpose::of(&purpose).ok_or_else(|| damaged("purpose"))?;
            all.push(Wallet {
                id: wallet_id(&id)?,
                kind: WalletKind::of(&kind).ok_or_else(|| damaged("kind"))?,
                purpose,
                owner_ref: EntityRef::parse(&owner).ok(),
                party_id: PartyId::parse(&owner).ok(),
                currency: Currency::parse(&currency).map_err(|_| damaged("currency"))?,
                number: token(&number)?,
                state,
                blocked_sides: sides,
                signing: WalletSigning::of(&signing).ok_or_else(|| damaged("signing"))?,
                is_default: purpose == WalletPurpose::Main,
                dormant_on,
                unclaimed_on: None,
                opened_at: at(opened)?,
                activated_at: activated.map(at).transpose()?,
                closed_at: closed.map(at).transpose()?,
                etag: token(&etag.to_string())?,
            });
        }
        Ok(all)
    }

    pub(super) async fn view(&self, tx: &mut Tx<'_>, id: WalletId) -> Result<Wallet, Fault> {
        let mut all = self.views(tx, &[RowId::new(id.to_bytes())]).await?;
        all.pop().ok_or_else(Fault::not_found)
    }

    pub(super) async fn holders_of(
        &self,
        tx: &mut Tx<'_>,
        id: WalletId,
    ) -> Result<Vec<WalletHolder>, Fault> {
        let rows = tx.all::<Holders>((RowId::new(id.to_bytes()),)).await?;
        rows.into_iter()
            .map(|(party, right, relation, state, accepted, ended)| {
                let relation = relation.map(|id| RelationId::parse(&id));
                Ok(WalletHolder {
                    party_id: PartyId::parse(&party).map_err(|_| damaged("party"))?,
                    right: WalletHolderRight::of(&right).ok_or_else(|| damaged("right"))?,
                    relation_id: relation.transpose().map_err(|_| damaged("relation"))?,
                    state: WalletHolderState::of(&state).ok_or_else(|| damaged("state"))?,
                    accepted_at: accepted.map(at).transpose()?,
                    ended_at: ended.map(at).transpose()?,
                })
            })
            .collect()
    }

    pub(super) async fn restrictions_of(
        &self,
        tx: &mut Tx<'_>,
        wallet: &Wallet,
    ) -> Result<Vec<WalletRestriction>, Fault> {
        let id = RowId::new(wallet.id.to_bytes());
        let rows = tx.all::<Restrictions>((id,)).await?;
        rows.into_iter()
            .map(|row| Ok(restriction(row, wallet.currency)?.shown))
            .collect()
    }

    /// One restriction with the currency of its wallet.
    pub(super) async fn restriction_by_id(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
    ) -> Result<Found, Fault> {
        let row = tx.optional::<OneRestriction>((id,)).await?;
        let row = row.ok_or_else(Fault::not_found)?;
        let wallet = self.find(tx, row.1).await?;
        let currency = Currency::parse(&wallet.currency).map_err(|_| damaged("currency"))?;
        restriction(row, currency)
    }

    pub(super) async fn balance_view(
        &self,
        tx: &mut Tx<'_>,
        wallet_id: WalletId,
    ) -> Result<WalletBalance, Fault> {
        let wallet = self.view(tx, wallet_id).await?;
        let rows = tx
            .all::<StateOf>((RowId::new(wallet_id.to_bytes()),))
            .await?;
        let Some((currency, booked, held, available, ..)) = rows.first().cloned() else {
            return Err(damaged("account"));
        };
        let currency = Currency::parse(&currency).map_err(|_| damaged("currency"))?;
        let mut holds = Vec::new();
        for (.., id, amount, reason, ends) in rows {
            let (Some(id), Some(amount), Some(reason)) = (id, amount, reason) else {
                continue;
            };
            let reason = WalletHoldReason::of(&reason).ok_or_else(|| damaged("reason"))?;
            // A hold of an order ends by lifting it, not at a time.
            let ends = ends.filter(|_| reason != WalletHoldReason::Order);
            holds.push(WalletHold {
                hold_id: HoldId::from_bytes(*id.as_bytes()).map_err(|_| damaged("id"))?,
                amount: Money::new(currency, amount),
                reason,
                expires_at: ends.map(at).transpose()?,
                review_on: None,
            });
        }
        Ok(WalletBalance {
            wallet_id,
            booked: Money::new(currency, booked),
            held: Money::new(currency, held),
            available: Money::new(currency, available),
            blocked_sides: wallet.blocked_sides,
            as_of: self.clock.now(),
            stale: false,
            holds,
        })
    }
}
