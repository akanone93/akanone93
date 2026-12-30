// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Setting and lifting restrictions (WAL-030 to WAL-035).

use kit_contract::{Code, UuidText};
use kit_db::{RowId, Tx};
use kit_ids::{Instant, StaffChangeId, StaffId, WalletId};
use kit_money::Money;

use crate::queries::{Lift, Restrict, Sides};
use crate::{
    Fault, WalletError, WalletEvent, WalletRestrictionSide, WalletRestrictionSource, WalletSides,
    WalletState, WalletStatusChanged, Wallets,
};

/// A restriction that is to act from now on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Restriction {
    /// Its ID, chosen by the caller, so that a repeat is one restriction.
    pub id: UuidText,
    /// The wallet.
    pub wallet_id: WalletId,
    /// Who sets it; only this source lifts it.
    pub source: WalletRestrictionSource,
    /// The side.
    pub side: WalletRestrictionSide,
    /// The ordered amount, for the side `amount` and no other.
    pub amount: Option<Money>,
    /// Why, for staff.
    pub reason_code: Code,
    /// What the customer may know.
    pub reason_class: Code,
    /// The case or order.
    pub order_ref: Option<Code>,
    /// When it ends by itself.
    pub ends_at: Option<Instant>,
    /// When staff looks at it again, as `YYYY-MM-DD`.
    pub review_on: Option<String>,
    /// The principal who sets it.
    pub set_by: String,
}

/// Two different members of staff and their change. The caller has checked both signatures
/// (`STF-030`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TwoStaff {
    /// Who asked for the release.
    pub first: StaffId,
    /// Who approved it.
    pub second: StaffId,
    /// The change that records both.
    pub change: StaffChangeId,
}

impl Wallets {
    /// Sets a restriction. It waits for payments that have checked the wallet and acts on every
    /// hold and posting that starts after this transaction (`WAL-030`).
    ///
    /// # Errors
    /// `NotFound`; `InvalidRequest` for an amount that does not fit the side or the wallet and
    /// for a review date that is missing or too far ahead.
    pub async fn restrict(&self, tx: &mut Tx<'_>, new: &Restriction) -> Result<(), Fault> {
        let amount_side = new.side == WalletRestrictionSide::Amount;
        if new.amount.is_some() != amount_side || new.amount.is_some_and(|a| a.minor_units() <= 0) {
            return Err(Fault::invalid("amount"));
        }
        // The system's own sources tell no more than their class either.
        if new.source == WalletRestrictionSource::Risk
            && new.reason_class.as_str() != "under_review"
        {
            return Err(Fault::invalid("reason_class"));
        }
        if new.order_ref.is_none()
            && matches!(
                new.source,
                WalletRestrictionSource::Risk | WalletRestrictionSource::Order
            )
        {
            return Err(Fault::invalid("order_ref"));
        }
        let id = kit_db::IdempotencyKey::parse(new.id.as_str()).map_err(Fault::General)?;
        let wallet = RowId::new(new.wallet_id.to_bytes());
        self.wallet_not_stopped(tx, new.wallet_id).await?;
        let row = self.find(tx, wallet).await?;
        if new
            .amount
            .is_some_and(|a| a.currency().code() != row.currency)
        {
            return Err(Fault::invalid("amount"));
        }
        let before = self.blocked_sides(tx, wallet).await?;
        let answer = tx
            .optional::<Restrict>((
                id.row(),
                wallet,
                new.source.code(),
                new.side.code(),
                new.reason_code.as_str(),
                new.reason_class.as_str(),
                new.order_ref.as_ref().map(Code::as_str),
                new.ends_at.map(Instant::unix_millis),
                new.review_on.as_deref(),
                &new.set_by,
                i32::from(self.settings.review_days),
                new.amount.map(Money::minor_units),
            ))
            .await?;
        match answer.as_ref().map(|(word,)| word.as_str()) {
            Some("done") => {
                let class = Some(new.reason_class.clone());
                if amount_side {
                    self.moved(tx, &[new.wallet_id], None).await?;
                }
                self.tell_status(tx, new.wallet_id, before, class).await
            }
            Some("not_found") => Err(Fault::not_found()),
            Some("review") => Err(Fault::invalid("review_on")),
            _ => Err(Fault::Damaged("answer")),
        }
    }

    /// Lifts a restriction of its own source. The sources `staff`, `risk` and `order` need two
    /// members of staff (`WAL-032`). Other restrictions stay. A repeat changes nothing.
    ///
    /// # Errors
    /// `NotFound`; `RestrictionOfOtherSource` for another source or without two signatures.
    pub async fn lift(
        &self,
        tx: &mut Tx<'_>,
        restriction: &UuidText,
        source: WalletRestrictionSource,
        by: &str,
        two: Option<TwoStaff>,
    ) -> Result<(), Fault> {
        self.not_reduced(tx).await?;
        let id = kit_db::IdempotencyKey::parse(restriction.as_str()).map_err(Fault::General)?;
        let first = two.map_or_else(|| by.to_owned(), |two| two.first.to_string());
        let second = two.map(|two| two.second.to_string());
        let change = two.map(|two| two.change.to_string());
        let answer = tx
            .optional::<Lift>((
                id.row(),
                source.code(),
                &first,
                second.as_deref(),
                change.as_deref(),
            ))
            .await?;
        let Some((word, wallet)) = answer else {
            return Err(Fault::Damaged("answer"));
        };
        match word.as_str() {
            "done" => {
                let wallet = wallet.ok_or(Fault::Damaged("answer"))?;
                let wallet = WalletId::from_bytes(*wallet.as_bytes());
                let wallet = wallet.map_err(|_| Fault::Damaged("id"))?;
                // After the change, so a stop rolls the whole of it back.
                self.wallet_not_stopped(tx, wallet).await?;
                self.give_back(tx, id.row()).await?;
                self.moved(tx, &[wallet], None).await?;
                self.tell_status(tx, wallet, None, None).await
            }
            "repeat" => Ok(()),
            "other_source" => Err(WalletError::RestrictionOfOtherSource.into()),
            "not_found" => Err(Fault::not_found()),
            _ => Err(Fault::Damaged("answer")),
        }
    }

    /// The union of the restrictions that act now.
    pub(crate) async fn blocked_sides(
        &self,
        tx: &mut Tx<'_>,
        wallet: RowId,
    ) -> Result<Option<WalletSides>, Fault> {
        let rows = tx.all::<Sides>((wallet,)).await?;
        let has = |side: &str| rows.iter().any(|(row,)| row == side || row == "both");
        Ok(Some(match (has("outgoing"), has("incoming")) {
            (true, true) => WalletSides::Both,
            (true, false) => WalletSides::Outgoing,
            (false, true) => WalletSides::Incoming,
            (false, false) => WalletSides::None,
        }))
    }

    async fn tell_status(
        &self,
        tx: &mut Tx<'_>,
        wallet_id: WalletId,
        before: Option<WalletSides>,
        reason_class: Option<Code>,
    ) -> Result<(), Fault> {
        let id = RowId::new(wallet_id.to_bytes());
        let after = self.blocked_sides(tx, id).await?;
        let after = after.unwrap_or(WalletSides::None);
        let state = |sides| {
            if sides == WalletSides::None {
                WalletState::Active
            } else {
                WalletState::Restricted
            }
        };
        let row = self.find(tx, id).await?;
        let event = WalletStatusChanged {
            wallet_id,
            party_id: kit_ids::PartyId::parse(&row.owner).ok(),
            old_state: before.map_or(WalletState::Restricted, state),
            new_state: state(after),
            blocked_sides: after,
            reason_class,
            next_step: None,
        };
        self.tell(tx, wallet_id, WalletEvent::StatusChanged(event))
            .await
    }
}
