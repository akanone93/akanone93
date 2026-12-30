// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What follows a change of money, in its transaction: the smallest balance is checked, orders
//! collect what has become available (WAL-033) and `wallet.balanceChanged` is written.

use kit_contract::{Code, UuidText};
use kit_db::{Constraint, DbError, RowId, Tx};
use kit_ids::{Instant, LedgerAccountId, MovementId, WalletId};
use kit_money::{Currency, Money};
use ledger::{HoldEnding, HoldPlacement, Intent, ModuleName};

use crate::queries::{CheckMinimum, Due, NoteCollected, OrderHolds};
use crate::{Fault, WalletBalanceChanged, WalletError, WalletEvent, Wallets};

/// A hold of an order without an end lasts this long; only lifting ends it.
const NO_END_MILLIS: i64 = 100 * 365 * 24 * 3600 * 1000;

/// What one booking takes out of one wallet.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Paid {
    pub(crate) wallet: WalletId,
    pub(crate) amount: Money,
}

/// The UUID of a row as text.
pub(crate) fn uuid_text(row: &RowId) -> Result<UuidText, Fault> {
    let mut text = String::with_capacity(36);
    for (nth, byte) in row.as_bytes().iter().enumerate() {
        if matches!(nth, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        std::fmt::Write::write_fmt(&mut text, format_args!("{byte:02x}"))
            .map_err(|_| Fault::Damaged("id"))?;
    }
    UuidText::parse(&text).map_err(|_| Fault::Damaged("id"))
}

pub(crate) fn of(amounts: &[Money], currency: Currency) -> i64 {
    let fits = |money: &&Money| money.currency() == currency;
    amounts
        .iter()
        .find(fits)
        .map_or(0, |money| money.minor_units())
}

fn own_intent(key: &str) -> Result<Intent, Fault> {
    Ok(Intent {
        module: ModuleName::parse("wallet").map_err(|_| Fault::Damaged("module"))?,
        key: Code::parse(key).map_err(|_| Fault::Damaged("code"))?,
    })
}

impl Wallets {
    /// Refuses a booking that has left less than `wallet.minimumBalance` in a paying wallet.
    /// The refusal is an error of the database, so the transaction cannot be completed.
    pub(crate) async fn keep_minimum(&self, tx: &mut Tx<'_>, paid: &[Paid]) -> Result<(), Fault> {
        let mut accounts = Vec::new();
        let mut amounts = Vec::new();
        let mut minima = Vec::new();
        let mut currency = None;
        for one in paid {
            let smallest = of(&self.settings.minimum, one.amount.currency());
            if smallest > 0 {
                let row = self.find(tx, RowId::new(one.wallet.to_bytes())).await?;
                accounts.push(row.account);
                amounts.push(one.amount.minor_units());
                minima.push(smallest);
                currency = Some(one.amount.currency());
            }
        }
        let Some(currency) = currency else {
            return Ok(());
        };
        let checked = tx
            .optional::<CheckMinimum>((&accounts, &amounts, &minima))
            .await;
        match checked {
            Ok(_) => Ok(()),
            Err(DbError::Refused {
                kind: Constraint::Check,
                name,
            }) => {
                let usable = name.strip_prefix("wallet_minimum.");
                let usable = usable.and_then(|units| units.parse::<i64>().ok());
                let usable = usable.ok_or(Fault::Damaged("minimum"))?;
                let available = Money::new(currency, usable);
                Err(WalletError::MinimumBalance { available }.into())
            }
            Err(error) => Err(error.into()),
        }
    }

    /// For each wallet that has changed: lets orders collect, then tells the new balance.
    pub(crate) async fn moved(
        &self,
        tx: &mut Tx<'_>,
        wallets: &[WalletId],
        movement: Option<MovementId>,
    ) -> Result<(), Fault> {
        let mut all: Vec<WalletId> = wallets.to_vec();
        all.sort_unstable_by_key(|wallet| wallet.to_bytes());
        all.dedup();
        for wallet in all {
            self.collect(tx, wallet).await?;
            let balance = self.balance(tx, wallet).await?;
            let origin = movement.map_or_else(|| "other_channel".to_owned(), |id| id.to_string());
            let event = WalletBalanceChanged {
                wallet_id: wallet,
                booked: balance.booked,
                available: balance.available,
                as_of: balance.as_of,
                origin: Code::parse(&origin).map_err(|_| Fault::Damaged("code"))?,
            };
            self.tell(tx, wallet, WalletEvent::BalanceChanged(event))
                .await?;
        }
        Ok(())
    }

    /// Holds for each order what is available above `wallet.protectedAmount`, up to the
    /// ordered amount.
    async fn collect(&self, tx: &mut Tx<'_>, wallet: WalletId) -> Result<(), Fault> {
        let due = tx.all::<Due>((RowId::new(wallet.to_bytes()),)).await?;
        for (restriction, remaining, collected, ends) in due {
            let balance = self.balance(tx, wallet).await?;
            let currency = balance.available.currency();
            let protected = of(&self.settings.protected, currency);
            let free = balance.available.minor_units().saturating_sub(protected);
            let take = free.min(remaining);
            if take <= 0 {
                continue;
            }
            let row = self.find(tx, RowId::new(wallet.to_bytes())).await?;
            let account_id = LedgerAccountId::from_bytes(*row.account.as_bytes())
                .map_err(|_| Fault::Damaged("account"))?;
            let (ending, at) = match ends {
                Some(at) => (HoldEnding::Time, at),
                None => (
                    HoldEnding::Decision,
                    self.clock.now().unix_millis().saturating_add(NO_END_MILLIS),
                ),
            };
            let placement = HoldPlacement {
                account_id,
                amount: Money::new(currency, take),
                movement_id: MovementId::new(&*self.clock, &*self.random),
                expires_at: Instant::from_unix_millis(at).map_err(|_| Fault::Damaged("time"))?,
                ending,
            };
            let key = format!("order:{}:{collected}", uuid_text(&restriction)?.as_str());
            let intent = own_intent(&key)?;
            let placed = self.ledger.place_hold(tx, &intent, &placement).await?;
            let hold = RowId::new(placed.hold.id.to_bytes());
            tx.optional::<NoteCollected>((restriction, hold, take))
                .await?;
        }
        Ok(())
    }

    /// Gives back what an order held, when its restriction is lifted.
    pub(crate) async fn give_back(&self, tx: &mut Tx<'_>, restriction: RowId) -> Result<(), Fault> {
        for (hold,) in tx.all::<OrderHolds>((restriction,)).await? {
            let id =
                kit_ids::HoldId::from_bytes(*hold.as_bytes()).map_err(|_| Fault::Damaged("id"))?;
            let intent = own_intent(&format!("lift:{}", uuid_text(&hold)?.as_str()))?;
            let release = ledger::LedgerHoldRelease {
                hold_id: id,
                amount: None,
            };
            let request = ledger::ReleaseHoldRequest { release };
            self.ledger.release_hold(tx, &intent, &request).await?;
        }
        Ok(())
    }
}
