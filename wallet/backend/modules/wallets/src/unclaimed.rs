// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Unclaimed money (WAL-064 to WAL-067). This module never calls `movement`: it publishes what
//! is due, books the journals of §15.3 when the movement `dormancy_transfer` asks for them,
//! and takes the result of a payment only with what the ledger shows.

use kit_contract::{Code, Token, UuidText};
use kit_db::{IdempotencyKey, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{JournalId, LedgerAccountId, MovementId, PartyId};
use kit_ids::{StaffChangeId, StaffId, WalletId};
use kit_money::{Currency, Money};
use ledger::{LedgerPosting, LedgerPostingLine, LedgerSide, OpenAccountRequest, PostRequest};

use crate::moved::uuid_text;
use crate::queries::{
    BookedUnclaimed, ClaimUnclaimed, CompletedHandOver, FailedUnclaimed, ListAmounts,
    PrepareUnclaimed, ReleaseHandOver, ReturnedUnclaimed, SweepUnclaimed, Unclaimed, WalletsOfItem,
};
use crate::unclaimed_rows::{Step, damaged, item, item_row, movement_id, step, wallet_id};
use crate::{
    Fault, ListUnclaimedRequest, ListUnclaimedResponse, WalletClaimAccepted, WalletError,
    WalletEvent, WalletHandOverReleased, WalletUnclaimedDue, WalletUnclaimedItem,
    WalletUnclaimedState, Wallets,
};

/// Why somebody other than the owner may have the money: what two staff have signed.
#[derive(Clone, Debug)]
pub struct OtherClaim {
    /// Who decided.
    pub decided: StaffId,
    /// The second person.
    pub second: StaffId,
    /// References of the documents.
    pub documents: Vec<Code>,
}

/// What a booking of an item did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Booked {
    /// The journal of this step is made now.
    Now(JournalId),
    /// It was booked before under this movement; nothing moved again.
    Before,
    /// The wallet no longer qualifies; nothing moves and nothing will.
    Withdrawn,
}

/// What a step of one item answered: `done`, or nothing that could be done.
fn done(word: Option<(Option<String>,)>) -> Result<(), Fault> {
    match word.and_then(|(word,)| word).as_deref() {
        Some("done") => Ok(()),
        Some("nothing") => Err(Fault::General(GeneralError::ChangedMeanwhile)),
        _ => Err(damaged()),
    }
}

impl Wallets {
    /// Creates one item for each wallet dormant for `wallet.unclaimedAfter` and publishes
    /// `wallet.unclaimedDue` (`WAL-064`). Returns how many.
    /// A wallet of `skip` is passed by. Where a stop order holds one, the round is refused with
    /// `WLT-0018`, and `skip` names it for the next round.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn sweep_unclaimed(
        &self,
        tx: &mut Tx<'_>,
        most: u16,
        skip: &mut Vec<RowId>,
    ) -> Result<usize, Fault> {
        let years = i32::from(self.settings.unclaimed_after_years);
        let made = tx
            .all::<SweepUnclaimed>((years, i32::from(most), skip.as_slice()))
            .await?;
        let round: Vec<_> = made.iter().filter_map(|row| row.1).collect();
        self.round_not_stopped(tx, &round, skip).await?;
        for row in &made {
            let (Some(id), Some(wallet), Some(currency), Some(units)) = row else {
                return Err(damaged());
            };
            let wallet = wallet_id(*wallet)?;
            let currency = Currency::parse(currency).map_err(|_| damaged())?;
            let event = WalletUnclaimedDue {
                item_id: uuid_text(id)?,
                wallet_id: wallet,
                amount: Money::new(currency, *units),
            };
            self.tell(tx, wallet, WalletEvent::UnclaimedDue(event))
                .await?;
        }
        Ok(made.len())
    }

    /// One item.
    ///
    /// # Errors
    /// `NotFound`.
    pub async fn unclaimed_item(
        &self,
        tx: &mut Tx<'_>,
        id: &UuidText,
    ) -> Result<WalletUnclaimedItem, Fault> {
        let params = (Some(item_row(id)?), None, None, None, None, 1);
        let row = tx.optional::<Unclaimed>(params).await?;
        item(row.ok_or_else(Fault::not_found)?)
    }

    /// Items by party, wallet and state, in pages of at most 100.
    pub(crate) async fn unclaimed_list(
        &self,
        tx: &mut Tx<'_>,
        request: &ListUnclaimedRequest,
    ) -> Result<ListUnclaimedResponse, Fault> {
        let size = request.page_size.unwrap_or(20);
        if !(1..=100).contains(&size) {
            return Err(Fault::invalid("page_size"));
        }
        let after = request.page_token.as_ref().map(|token| {
            IdempotencyKey::parse(token.as_str())
                .map(IdempotencyKey::row)
                .map_err(|_| Fault::invalid("page_token"))
        });
        let party = request.party_id.map(|party| party.to_string());
        let params = (
            None,
            party.as_deref(),
            request.wallet_id.map(|id| RowId::new(id.to_bytes())),
            request.state.map(WalletUnclaimedState::code),
            after.transpose()?,
            i64::from(size).saturating_add(1),
        );
        let rows = tx.all::<Unclaimed>(params).await?;
        let mut items = rows.into_iter().map(item).collect::<Result<Vec<_>, _>>()?;
        let full = usize::try_from(size).map_err(|_| damaged())?;
        let more = items.len() > full;
        items.truncate(full);
        let next = items.last().filter(|_| more);
        let next = next.map(|last| Token::parse(last.id.as_str()));
        Ok(ListUnclaimedResponse {
            items,
            next_page_token: next.transpose().map_err(|_| damaged())?,
            as_of: self.clock.now(),
        })
    }

    /// Stops the step when a stop order covers a wallet of the item or the receiver.
    async fn item_not_stopped(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
        receiver: Option<WalletId>,
    ) -> Result<(), Fault> {
        let of = tx.optional::<WalletsOfItem>((id,)).await?;
        let (wallet, kept) = of.ok_or_else(Fault::not_found)?;
        self.wallet_not_stopped(tx, wallet_id(wallet)?).await?;
        match receiver.map_or_else(|| kept.map(wallet_id).transpose(), |id| Ok(Some(id)))? {
            Some(receiver) => self.wallet_not_stopped(tx, receiver).await,
            None => Ok(()),
        }
    }

    /// Accepts a claim on kept money: of the owner, whose confirmation the caller has, or with
    /// `other` of somebody else (`WAL-065`). The money moves with [`Self::book_unclaimed`].
    ///
    /// # Errors
    /// `NotFound` for who is not the owner and for a receiver that is no open wallet of the
    /// claimant; `ClaimNotProven`; `ChangedMeanwhile` when another step has won.
    pub async fn claim(
        &self,
        tx: &mut Tx<'_>,
        id: &UuidText,
        receiver: WalletId,
        claimant: PartyId,
        other: Option<&OtherClaim>,
    ) -> Result<(), Fault> {
        let row = item_row(id)?;
        self.item_not_stopped(tx, row, Some(receiver)).await?;
        let decided = other.map(|o| o.decided.to_string());
        let second = other.map(|o| o.second.to_string());
        let documents = other.map(|o| o.documents.iter().map(|d| d.as_str().to_owned()));
        let documents: Vec<String> = documents.into_iter().flatten().collect();
        let params = (
            row,
            RowId::new(receiver.to_bytes()),
            &*claimant.to_string(),
            decided.as_deref(),
            second.as_deref(),
            documents.as_slice(),
        );
        let word = tx.optional::<ClaimUnclaimed>(params).await?;
        match word.and_then(|(word,)| word).as_deref() {
            Some("done") => {
                let amount = self.unclaimed_item(tx, id).await?.amount;
                let event = WalletClaimAccepted {
                    item_id: id.clone(),
                    amount,
                };
                self.tell(tx, id.as_str(), WalletEvent::ClaimAccepted(event))
                    .await
            }
            Some("repeat") => Ok(()),
            Some("not_found" | "receiver") => Err(Fault::not_found()),
            Some("not_proven") => Err(not_proven()),
            Some("taken") => Err(Fault::General(GeneralError::ChangedMeanwhile)),
            _ => Err(damaged()),
        }
    }

    /// Releases a list of items for payment to the authority, signed by two staff: all of them
    /// or none (`WAL-067`). Returns the list and its total for each currency.
    ///
    /// # Errors
    /// `FeatureDisabled` where `wallet.handOver` is off; `NotFound`; `ChangedMeanwhile` for an
    /// item that is not kept, too young, too small or whose owner came back.
    pub async fn release_hand_over(
        &self,
        tx: &mut Tx<'_>,
        items: &[UuidText],
        authority: &Code,
        first: StaffId,
        second: StaffId,
    ) -> Result<(UuidText, Vec<Money>), Fault> {
        let Some(rule) = &self.settings.hand_over else {
            return Err(Fault::General(GeneralError::FeatureDisabled));
        };
        if first == second || !(1..=100).contains(&items.len()) {
            return Err(Fault::invalid("item_ids"));
        }
        let rows = items.iter().map(item_row).collect::<Result<Vec<_>, _>>()?;
        for row in &rows {
            self.item_not_stopped(tx, *row, None).await?;
        }
        let list = RowId::new(StaffChangeId::new(&*self.clock, &*self.random).to_bytes());
        let smallest = rule.smallest.iter();
        let (currencies, smallest): (Vec<String>, Vec<i64>) = smallest
            .map(|m| (m.currency().code().to_owned(), m.minor_units()))
            .unzip();
        let params = (
            list,
            rows.as_slice(),
            authority.as_str(),
            &*first.to_string(),
            &*second.to_string(),
            i32::from(rule.wait_days),
            currencies.as_slice(),
            smallest.as_slice(),
        );
        let word = tx.optional::<ReleaseHandOver>(params).await?;
        match word.and_then(|(word,)| word).as_deref() {
            Some("done") => {}
            Some("not_found") => return Err(Fault::not_found()),
            Some("taken") => return Err(Fault::General(GeneralError::ChangedMeanwhile)),
            _ => return Err(damaged()),
        }
        let mut amounts = Vec::new();
        for (currency, units) in tx.all::<ListAmounts>((list,)).await? {
            let currency = Currency::parse(&currency).map_err(|_| damaged())?;
            amounts.push(Money::new(currency, units.ok_or_else(damaged)?));
        }
        let list_id = uuid_text(&list)?;
        let event = WalletHandOverReleased {
            list_id: list_id.clone(),
            amounts: amounts.clone(),
        };
        self.tell(tx, list_id.as_str(), WalletEvent::HandOverReleased(event))
            .await?;
        Ok((list_id, amounts))
    }

    /// Books what an item waits for, for the movement `dormancy_transfer` of this ID: into
    /// `2600`, to the receiver of a claim or to the authority (§15.3). Hold-free, in one
    /// transaction with the state, so nothing is ever half done. A repeat moves nothing.
    ///
    /// # Errors
    /// `NotFound`; `ChangedMeanwhile` for an item that waits for no booking or was booked under
    /// another movement; those of the ledger.
    pub async fn book_unclaimed(
        &self,
        tx: &mut Tx<'_>,
        id: &UuidText,
        movement: MovementId,
    ) -> Result<Booked, Fault> {
        let row = item_row(id)?;
        self.item_not_stopped(tx, row, None).await?;
        let found = tx.optional::<PrepareUnclaimed>((row,)).await?;
        let found = found.ok_or_else(damaged)?;
        let step = match found.0.as_deref() {
            Some("book") => step(found)?,
            Some("withdrawn") => return Ok(Booked::Withdrawn),
            Some("booked") if movement_id(found.7)? == Some(movement) => return Ok(Booked::Before),
            _ => return Err(Fault::General(GeneralError::ChangedMeanwhile)),
        };
        let journal = self.post_step(tx, &step, movement).await?;
        let params = (
            row,
            RowId::new(journal.to_bytes()),
            RowId::new(movement.to_bytes()),
        );
        tx.optional::<BookedUnclaimed>(params).await?;
        Ok(Booked::Now(journal))
    }

    pub(crate) async fn institution(
        &self,
        tx: &mut Tx<'_>,
        code: &str,
        currency: Currency,
    ) -> Result<LedgerAccountId, Fault> {
        let request = OpenAccountRequest {
            code: Code::parse(code).map_err(|_| damaged())?,
            currency,
            owner_ref: None,
            policy: None,
            overdraft_limit: None,
            busy: false,
        };
        Ok(self.ledger.open_account(tx, &request).await?.account.id)
    }

    async fn post_step(
        &self,
        tx: &mut Tx<'_>,
        step: &Step,
        movement: MovementId,
    ) -> Result<JournalId, Fault> {
        let debit = if let Some(account) = step.debit {
            account
        } else {
            self.institution(tx, "2600", step.currency).await?
        };
        let credit = if let Some(account) = step.credit {
            account
        } else {
            let code = if step.name == "in" { "2600" } else { "2420" };
            self.institution(tx, code, step.currency).await?
        };
        let line = |account_id, side| LedgerPostingLine {
            account_id,
            side,
            amount: Money::new(step.currency, step.amount),
        };
        let posting = LedgerPosting {
            source_key: step.key.clone(),
            movement_id: movement,
            rule: Code::parse("dormancy_transfer:1").map_err(|_| damaged())?,
            kind: Code::parse("dormancy_transfer").map_err(|_| damaged())?,
            reverses: None,
            business_date: None,
            value_date: None,
            lines: vec![
                line(debit, LedgerSide::Debit),
                line(credit, LedgerSide::Credit),
            ],
            captures: Vec::new(),
        };
        let booked = self.ledger.post(tx, &PostRequest { posting }).await?;
        Ok(booked.id)
    }

    /// The movement of a claim or of a list was refused or has failed before anything was
    /// booked: the money stays kept and can be claimed again.
    ///
    /// # Errors
    /// `ChangedMeanwhile` when the payment is booked or was never ordered.
    pub async fn unclaimed_failed(&self, tx: &mut Tx<'_>, id: &UuidText) -> Result<(), Fault> {
        done(tx.optional::<FailedUnclaimed>((item_row(id)?,)).await?)
    }

    /// The payment to the authority is completed: the item is `handed_over` and stays claimable.
    ///
    /// # Errors
    /// `ChangedMeanwhile` for another movement or an item that was not sent.
    pub async fn hand_over_completed(
        &self,
        tx: &mut Tx<'_>,
        id: &UuidText,
        movement: MovementId,
    ) -> Result<(), Fault> {
        let params = (item_row(id)?, RowId::new(movement.to_bytes()));
        done(tx.optional::<CompletedHandOver>(params).await?)
    }

    /// The money is in `2600` again: the failed payment to the authority was reversed, or the
    /// authority paid back after a claim. The database checks the journal of this movement.
    ///
    /// # Errors
    /// `ChangedMeanwhile` for a journal that does not fit or was used before.
    pub async fn unclaimed_returned(
        &self,
        tx: &mut Tx<'_>,
        id: &UuidText,
        movement: MovementId,
        journal: JournalId,
    ) -> Result<(), Fault> {
        let params = (
            item_row(id)?,
            RowId::new(journal.to_bytes()),
            RowId::new(movement.to_bytes()),
        );
        done(tx.optional::<ReturnedUnclaimed>(params).await?)
    }
}

/// The refusal for a claim without documents or two staff.
pub(crate) fn not_proven() -> Fault {
    Code::parse("certificate").map_or_else(
        |_| damaged(),
        |document| {
            WalletError::ClaimNotProven {
                documents: vec![document],
            }
            .into()
        },
    )
}
