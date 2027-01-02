// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Unused wallets: notices, dormancy and waking (WAL-060 to WAL-063).

use kit_contract::Code;
use kit_db::{DbError, RowId, Tx, Work};
use kit_errors::GeneralError;
use kit_ids::{BusinessDate, PartyId, WalletId};

use crate::queries::{NoticeDormancy, Reactivate, SweepDormant};
use crate::{
    Fault, WalletBecameDormant, WalletDormancyNear, WalletEvent, WalletSides, WalletState,
    WalletStatusChanged, Wallets,
};

/// Whether the identity of a person is verified and still valid.
pub trait Identities: Send + Sync {
    /// `Some(true)` only when it is certain. No answer counts as not valid.
    fn verified<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        party: PartyId,
    ) -> Work<'t, Option<bool>, DbError>;
}

/// Until the identities are connected no wallet is woken.
pub(crate) struct NoIdentities;

impl Identities for NoIdentities {
    fn verified<'t>(&'t self, _: &'t mut Tx<'_>, _: PartyId) -> Work<'t, Option<bool>, DbError> {
        Box::pin(async { Ok(None) })
    }
}

/// One wallet that a sweep has named.
struct Named {
    wallet: WalletId,
    party: Option<PartyId>,
    day: BusinessDate,
    next_step: Code,
}

fn named((wallet, owner, day): &(RowId, String, String)) -> Result<Named, Fault> {
    let wallet = WalletId::from_bytes(*wallet.as_bytes()).map_err(|_| Fault::Damaged("id"))?;
    Ok(Named {
        wallet,
        party: PartyId::parse(owner).ok(),
        day: BusinessDate::parse(day).map_err(|_| Fault::Damaged("day"))?,
        next_step: Code::parse("wallet/reactivate").map_err(|_| Fault::Damaged("code"))?,
    })
}

impl Wallets {
    /// Publishes `wallet.dormancyNear` for the notices of `wallet.dormancyNotice` that are due,
    /// each once (`WAL-061`). Returns how many wallets were named.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn notice_dormancy(&self, tx: &mut Tx<'_>, most: u16) -> Result<usize, Fault> {
        let months = i32::from(self.settings.dormant_after_months);
        let days = self.settings.dormancy_notice_days.iter();
        let days: Vec<i32> = days.map(|day| i32::from(*day)).collect();
        let near = tx.all::<NoticeDormancy>((months, &days, i32::from(most)));
        let near = near.await?;
        for row in &near {
            let one = named(row)?;
            let event = WalletDormancyNear {
                wallet_id: one.wallet,
                party_id: one.party,
                dormant_on: one.day,
                next_step: one.next_step,
            };
            self.tell(tx, one.wallet, WalletEvent::DormancyNear(event))
                .await?;
        }
        Ok(near.len())
    }

    /// Sets dormant what the owner has not used for `wallet.dormantAfter` (`WAL-062`). No money
    /// moves and nothing is charged. Returns how many.
    /// A wallet of `skip` is passed by. Where a stop order holds one, the round is refused with
    /// `WLT-0018`, and `skip` names it for the next round.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn sweep_dormant(
        &self,
        tx: &mut Tx<'_>,
        most: u16,
        skip: &mut Vec<RowId>,
    ) -> Result<usize, Fault> {
        let months = i32::from(self.settings.dormant_after_months);
        let slept = tx
            .all::<SweepDormant>((months, i32::from(most), skip.as_slice()))
            .await?;
        let round: Vec<_> = slept.iter().map(|row| row.0).collect();
        self.round_not_stopped(tx, &round, skip).await?;
        for row in &slept {
            let one = named(row)?;
            let event = WalletBecameDormant {
                wallet_id: one.wallet,
                party_id: one.party,
                dormant_on: one.day,
                next_step: one.next_step,
            };
            self.tell(tx, one.wallet, WalletEvent::BecameDormant(event))
                .await?;
        }
        Ok(slept.len())
    }

    /// Wakes a dormant wallet at once. The caller has the confirmation of this person.
    ///
    /// # Errors
    /// `NotFound` for who is not the owner; `NotAllowed` unless the identity is certainly valid.
    pub async fn reactivate(
        &self,
        tx: &mut Tx<'_>,
        wallet: WalletId,
        party: PartyId,
    ) -> Result<(), Fault> {
        self.not_reduced(tx).await?;
        self.wallet_not_stopped(tx, wallet).await?;
        let id = RowId::new(wallet.to_bytes());
        if self.identities.verified(tx, party).await? != Some(true) {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let answer = tx.optional::<Reactivate>((id, &party.to_string())).await?;
        match answer.as_ref().map(|(word,)| word.as_str()) {
            Some("done") => {}
            Some("not_found") => return Err(Fault::not_found()),
            // A claim or the hand-over of the kept money has won (`WAL-066`).
            Some("taken") => return Err(Fault::General(GeneralError::ChangedMeanwhile)),
            _ => return Err(Fault::Damaged("answer")),
        }
        let sides = self.blocked_sides(tx, id).await?;
        let sides = sides.unwrap_or(WalletSides::None);
        let new_state = if sides == WalletSides::None {
            WalletState::Active
        } else {
            WalletState::Restricted
        };
        let event = WalletStatusChanged {
            wallet_id: wallet,
            party_id: Some(party),
            old_state: WalletState::Dormant,
            new_state,
            blocked_sides: sides,
            reason_class: None,
            next_step: None,
        };
        self.tell(tx, wallet, WalletEvent::StatusChanged(event))
            .await
    }
}
