// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Estates (WAL-071, WAL-072): two staff release the shares, the money gathers in `2600` and
//! every share leaves it alone, booked for the movement that pays it.

use kit_contract::{Code, EntityRef, UuidText};
use kit_db::{IdempotencyKey, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{JournalId, LedgerAccountId, MovementId, PartyId, StaffChangeId, StaffId, WalletId};
use kit_money::{Currency, Money, Ppm};
use ledger::{LedgerPosting, LedgerPostingLine, LedgerSide, OpenAccountRequest, PostRequest};

use crate::moved::uuid_text;
use crate::queries::{
    BookedEstate, Estate, EstateShares, FailedEstate, PrepareEstate, ReleaseEstate,
};
use crate::unclaimed_rows::{damaged, movement_id, wallet_id};
use crate::{
    Booked, Fault, WalletError, WalletEstate, WalletEstateReleased, WalletEstateState, WalletEvent,
    WalletShare, WalletShareProposal, WalletShareState, Wallets,
};

fn row(id: &UuidText) -> Result<RowId, Fault> {
    let key = IdempotencyKey::parse(id.as_str()).map_err(Fault::General)?;
    Ok(key.row())
}

impl Wallets {
    /// Releases the estate of a person who has died, or its failed shares again: documents,
    /// shares that are the whole and two different staff (`WAL-071`, `WAL-072`).
    ///
    /// # Errors
    /// `SharesInvalid`; `NotFound` for a person not known to have died, for a receiver that is
    /// no open wallet of another living person, or where nothing is to pay;
    /// `ChangedMeanwhile` while a hold or block stands or no share has failed;
    /// `FeatureDisabled` for a receiver outside the wallets.
    pub async fn release_estate(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        shares: &[WalletShareProposal],
        documents: &[Code],
        first: StaffId,
        second: StaffId,
    ) -> Result<UuidText, Fault> {
        let mut receivers = Vec::with_capacity(shares.len());
        let mut ppm = Vec::with_capacity(shares.len());
        if shares.len() > usize::from(self.settings.estate_shares) {
            return Err(WalletError::SharesInvalid.into());
        }
        for share in shares {
            // An account outside cannot be checked here.
            let wallet = WalletId::parse(share.receiver_ref.as_str())
                .map_err(|_| Fault::General(GeneralError::FeatureDisabled))?;
            self.wallet_not_stopped(tx, wallet).await?;
            receivers.push(RowId::new(wallet.to_bytes()));
            ppm.push(i64::from(share.share.parts()));
        }
        let new = RowId::new(StaffChangeId::new(&*self.clock, &*self.random).to_bytes());
        let change = RowId::new(StaffChangeId::new(&*self.clock, &*self.random).to_bytes());
        let documents: Vec<String> = documents.iter().map(|d| d.as_str().to_owned()).collect();
        let params = (
            new,
            &*party.to_string(),
            receivers.as_slice(),
            ppm.as_slice(),
            documents.as_slice(),
            &*first.to_string(),
            &*second.to_string(),
            change,
            i32::from(self.settings.estate_shares),
        );
        let answer = tx.optional::<ReleaseEstate>(params).await?;
        let (word, estate, currency, total) = answer.ok_or_else(damaged)?;
        match word.as_deref() {
            Some("done") => {}
            Some("shares") => return Err(WalletError::SharesInvalid.into()),
            Some("not_dead" | "receiver" | "nothing") => return Err(Fault::not_found()),
            Some("blocked" | "unchanged") => {
                return Err(Fault::General(GeneralError::ChangedMeanwhile));
            }
            _ => return Err(damaged()),
        }
        let currency = currency.ok_or_else(damaged)?;
        let currency = Currency::parse(&currency).map_err(|_| damaged())?;
        let id = uuid_text(&estate.ok_or_else(damaged)?)?;
        let event = WalletEstateReleased {
            estate_id: id.clone(),
            amounts: vec![Money::new(currency, total.ok_or_else(damaged)?)],
        };
        self.tell(tx, id.as_str(), WalletEvent::EstateReleased(event))
            .await?;
        Ok(id)
    }

    /// One estate with its latest signatures.
    ///
    /// # Errors
    /// `NotFound`.
    pub async fn estate(&self, tx: &mut Tx<'_>, id: &UuidText) -> Result<WalletEstate, Fault> {
        let key = row(id)?;
        let found = tx.optional::<Estate>((key,)).await?;
        let (party, currency, state, documents, first, second, change) =
            found.ok_or_else(Fault::not_found)?;
        let currency = Currency::parse(&currency).map_err(|_| damaged())?;
        let mut shares = Vec::new();
        for (receiver, ppm, amount, state, movement) in tx.all::<EstateShares>((key,)).await? {
            let receiver = EntityRef::parse(&wallet_id(receiver)?.to_string());
            let state = WalletShareState::ALL.iter().find(|k| k.code() == state);
            shares.push(WalletShare {
                receiver_ref: receiver.map_err(|_| damaged())?,
                share: Ppm::new(ppm).map_err(|_| damaged())?,
                amounts: vec![Money::new(currency, amount)],
                movement_ids: movement_id(movement)?.into_iter().collect(),
                state: *state.ok_or_else(damaged)?,
            });
        }
        let documents = documents.iter().map(|d| Code::parse(d));
        let state = WalletEstateState::ALL.iter().find(|k| k.code() == state);
        let change = StaffChangeId::from_bytes(*change.as_bytes()).map_err(|_| damaged())?;
        Ok(WalletEstate {
            id: id.clone(),
            party_id: PartyId::parse(&party).map_err(|_| damaged())?,
            shares,
            documents: documents.collect::<Result<_, _>>().map_err(|_| damaged())?,
            prepared_by: StaffId::parse(&first).map_err(|_| damaged())?,
            approved_by: Some(StaffId::parse(&second).map_err(|_| damaged())?),
            change_id: Some(change),
            state: *state.ok_or_else(damaged)?,
        })
    }

    /// Books a part of an estate for the movement `dormancy_transfer` of this ID: `place` 0
    /// gathers the money of the person in `2600`, every other place pays that share. A repeat
    /// moves nothing.
    ///
    /// # Errors
    /// `ChangedMeanwhile` for a part that waits for no booking, a receiver that cannot take
    /// money now or another movement; those of the ledger.
    pub async fn book_estate(
        &self,
        tx: &mut Tx<'_>,
        id: &UuidText,
        place: u16,
        movement: MovementId,
    ) -> Result<Booked, Fault> {
        let (key, place) = (row(id)?, i32::from(place));
        let found = tx.optional::<PrepareEstate>((key, place)).await?;
        let (word, currency, amount, source, before, wallets, accounts, amounts) =
            found.ok_or_else(damaged)?;
        match word.as_deref() {
            Some("book") => {}
            Some("booked") if movement_id(before)? == Some(movement) => return Ok(Booked::Before),
            _ => return Err(Fault::General(GeneralError::ChangedMeanwhile)),
        }
        for wallet in wallets.ok_or_else(damaged)? {
            self.wallet_not_stopped(tx, wallet_id(wallet)?).await?;
        }
        let currency = currency.ok_or_else(damaged)?;
        let currency = Currency::parse(&currency).map_err(|_| damaged())?;
        let request = OpenAccountRequest {
            code: Code::parse("2600").map_err(|_| damaged())?,
            currency,
            owner_ref: None,
            policy: None,
            overdraft_limit: None,
            busy: false,
        };
        let kept = self.ledger.open_account(tx, &request).await?.account.id;
        let line = |account_id, side, units| LedgerPostingLine {
            account_id,
            side,
            amount: Money::new(currency, units),
        };
        let mut lines = Vec::new();
        let listed = accounts.ok_or_else(damaged)?.into_iter();
        for (account, units) in listed.zip(amounts.ok_or_else(damaged)?) {
            let account = LedgerAccountId::from_bytes(*account.as_bytes());
            let side = if place == 0 {
                LedgerSide::Debit
            } else {
                LedgerSide::Credit
            };
            lines.push(line(account.map_err(|_| damaged())?, side, units));
        }
        let total = amount.ok_or_else(damaged)?;
        let side = if place == 0 {
            LedgerSide::Credit
        } else {
            LedgerSide::Debit
        };
        lines.push(line(kept, side, total));
        let journal = self
            .post_transfer(tx, source.ok_or_else(damaged)?, movement, lines)
            .await?;
        let params = (
            key,
            place,
            RowId::new(journal.to_bytes()),
            RowId::new(movement.to_bytes()),
        );
        tx.optional::<BookedEstate>(params).await?;
        Ok(Booked::Now(journal))
    }

    async fn post_transfer(
        &self,
        tx: &mut Tx<'_>,
        source: String,
        movement: MovementId,
        lines: Vec<LedgerPostingLine>,
    ) -> Result<JournalId, Fault> {
        let posting = LedgerPosting {
            source_key: Code::parse(&source).map_err(|_| damaged())?,
            movement_id: movement,
            rule: Code::parse("dormancy_transfer:1").map_err(|_| damaged())?,
            kind: Code::parse("dormancy_transfer").map_err(|_| damaged())?,
            reverses: None,
            business_date: None,
            value_date: None,
            lines,
            captures: Vec::new(),
        };
        Ok(self.ledger.post(tx, &PostRequest { posting }).await?.id)
    }

    /// The movement of a share was refused or has failed before anything was booked: its money
    /// stays in `2600`, the other shares are not touched (`WAL-072`).
    ///
    /// # Errors
    /// `ChangedMeanwhile` for a share that is paid or does not wait.
    pub async fn estate_failed(
        &self,
        tx: &mut Tx<'_>,
        id: &UuidText,
        place: u16,
    ) -> Result<(), Fault> {
        let params = (row(id)?, i32::from(place));
        let word = tx.optional::<FailedEstate>(params).await?;
        match word.and_then(|(word,)| word).as_deref() {
            Some("done") => Ok(()),
            _ => Err(Fault::General(GeneralError::ChangedMeanwhile)),
        }
    }
}
