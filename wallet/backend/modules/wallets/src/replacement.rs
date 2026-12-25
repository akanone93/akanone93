// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Replacement of a currency (WAL-091): a currency per wallet is for life, so each wallet of
//! the old currency gets a successor and one booking, and closes. One transaction for each
//! wallet, so a stop is continued where it was.

use kit_contract::Code;
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{JournalId, LedgerAccountId, MovementId, PartyId, WalletId};
use kit_money::{Currency, Money};
use ledger::{LedgerPosting, LedgerPostingLine, LedgerSide, PostRequest};

use crate::number::new_number;
use crate::opening::account_code;
use crate::queries::{Carried, FixReplacement, ReplacementProof as Proof, Succeed, ToCarry};
use crate::unclaimed_rows::{damaged, wallet_id};
use crate::{Fault, WalletKind, Wallets};

/// How a converted amount is rounded, as the pack says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    /// Half goes up.
    HalfUp,
    /// Half goes to the even amount.
    HalfEven,
    /// Always down.
    Down,
    /// Always up.
    Up,
}

/// The terms of a replacement.
#[derive(Clone, Copy, Debug)]
pub struct Replacement<'a> {
    /// The currency that goes.
    pub from: Currency,
    /// The currency that comes.
    pub to: Currency,
    /// New whole units for one old whole unit, as `digits[.digits]`.
    pub rate: &'a str,
    /// How an amount is rounded.
    pub rounding: Rounding,
    /// The day from which the new currency is in force, `YYYY-MM-DD`.
    pub day: &'a str,
}

/// What became of one wallet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarryOver {
    /// Carried now, or before: the successor and both amounts.
    Done {
        /// The wallet in the new currency.
        successor: WalletId,
        /// What stood in the old wallet.
        old: Money,
        /// What the successor got for it.
        new: Money,
    },
    /// Something binds the money; the wallet stays as it is.
    Held,
    /// Closed, unknown or of a currency that is not replaced today.
    Nothing,
}

/// The sums of a replacement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReplacementProof {
    /// Wallets carried over.
    pub carried: i64,
    /// Their old amounts, in old minor units.
    pub old_total: i128,
    /// What their successors got, in new minor units.
    pub new_total: i128,
    /// What rounding added, in parts of a new minor unit: `new * denominator - old * numerator`.
    pub rounded: i128,
    /// Wallets of the old currency that are not closed.
    pub remaining: i64,
}

fn greatest(mut a: i128, mut b: i128) -> Option<i128> {
    while b != 0 {
        (a, b) = (b, a.checked_rem(b)?);
    }
    Some(a)
}

/// The rate between minor units as a reduced fraction.
fn ratio(rate: &str, from: u8, to: u8) -> Option<(i64, i64)> {
    let (whole, part) = rate.split_once('.').unwrap_or((rate, ""));
    let digits = format!("{whole}{part}");
    if whole.is_empty() || part.len() > 12 || !digits.bytes().all(|one| one.is_ascii_digit()) {
        return None;
    }
    let ten = |power: u32| 10_i128.checked_pow(power);
    let top = digits.parse::<i128>().ok()?.checked_mul(ten(to.into())?)?;
    let below = u32::try_from(part.len()).ok()?.checked_add(from.into())?;
    let bottom = ten(below)?;
    let common = greatest(top, bottom)?;
    let top = i64::try_from(top.checked_div(common)?).ok()?;
    let bottom = i64::try_from(bottom.checked_div(common)?).ok()?;
    (top > 0).then_some((top, bottom))
}

impl Wallets {
    /// Fixes the terms of a replacement, once. The same terms again change nothing.
    ///
    /// # Errors
    /// `Invalid` for a rate that is no positive decimal; `ChangedMeanwhile` for other terms.
    pub async fn fix_replacement(
        &self,
        tx: &mut Tx<'_>,
        terms: &Replacement<'_>,
    ) -> Result<(), Fault> {
        let (from, to) = (terms.from, terms.to);
        let (top, bottom) = ratio(terms.rate, from.decimals(), to.decimals())
            .ok_or_else(|| Fault::invalid("rate"))?;
        let rounding = match terms.rounding {
            Rounding::HalfUp => "half_up",
            Rounding::HalfEven => "half_even",
            Rounding::Down => "down",
            Rounding::Up => "up",
        };
        let params = (from.code(), to.code(), top, bottom, rounding, terms.day);
        match tx.optional::<FixReplacement>(params).await? {
            Some((Some(word),)) if word == "done" || word == "same" => Ok(()),
            _ => Err(Fault::General(GeneralError::ChangedMeanwhile)),
        }
    }

    /// Up to `most` open wallets of a currency after `after`, by their identity.
    ///
    /// # Errors
    /// The database.
    pub async fn to_carry(
        &self,
        tx: &mut Tx<'_>,
        from: Currency,
        after: Option<WalletId>,
        most: u16,
    ) -> Result<Vec<WalletId>, Fault> {
        let after = RowId::new(after.map_or([0; 16], WalletId::to_bytes));
        let params = (from.code(), after, i64::from(most));
        let rows = tx.all::<ToCarry>(params).await?;
        rows.into_iter().map(|(row,)| wallet_id(row)).collect()
    }

    /// Carries one wallet into the new currency: the successor, one booking through `1400`
    /// with a key fixed for ever, and the old wallet closed; all or nothing.
    ///
    /// # Errors
    /// `ReducedService` in `safe`; the ledger's refusal.
    pub async fn carry_over(
        &self,
        tx: &mut Tx<'_>,
        wallet: WalletId,
        from: Currency,
        movement: MovementId,
    ) -> Result<CarryOver, Fault> {
        self.not_reduced(tx).await?;
        self.wallet_not_stopped(tx, wallet).await?;
        let old_row = RowId::new(wallet.to_bytes());
        let mut tries = 0_u8;
        let answer = loop {
            let id = WalletId::new(&*self.clock, &*self.random);
            let number = new_number(&*self.random, self.settings.number_digits)?;
            let params = (old_row, RowId::new(id.to_bytes()), number.as_str());
            let answer = tx.optional::<Succeed>(params).await?.ok_or_else(damaged)?;
            tries = tries.saturating_add(1);
            if answer.0.as_deref() != Some("number") || tries >= 3 {
                break answer;
            }
        };
        let (word, successor, kind, owner, to, old, new, account) = answer;
        let word = word.ok_or_else(damaged)?;
        match word.as_str() {
            "nothing" => return Ok(CarryOver::Nothing),
            "held" => return Ok(CarryOver::Held),
            "before" | "made" | "ready" => {}
            _ => return Err(damaged()),
        }
        let successor = wallet_id(successor.ok_or_else(damaged)?)?;
        let to = to.and_then(|code| Currency::parse(&code).ok());
        let to = to.ok_or_else(damaged)?;
        let old = Money::new(from, old.ok_or_else(damaged)?);
        let new = Money::new(to, new.ok_or_else(damaged)?);
        let done = CarryOver::Done {
            successor,
            old,
            new,
        };
        if word == "before" {
            return Ok(done);
        }
        // The ledger gives the account of the successor, opening it if it is new.
        let kind = kind.ok_or_else(damaged)?;
        let kind = WalletKind::ALL.iter().find(|known| known.code() == kind);
        let code = account_code(*kind.ok_or_else(damaged)?)?;
        let next = self.open_account(tx, code, successor, to).await?;
        let account = account.ok_or_else(damaged)?;
        let journal = if old.minor_units() == 0 {
            None
        } else {
            Some(
                self.post_replacement(tx, (wallet, account), next, (old, new), movement)
                    .await?,
            )
        };
        let owner = owner.ok_or_else(damaged)?;
        let party = PartyId::parse(&owner).ok();
        self.close_account_of(tx, wallet, party, account, "replacement")
            .await?;
        let journal = journal.map(|one| RowId::new(one.to_bytes()));
        let params = (old_row, RowId::new(successor.to_bytes()), journal);
        tx.optional::<Carried>(params).await?;
        Ok(done)
    }

    async fn post_replacement(
        &self,
        tx: &mut Tx<'_>,
        (wallet, account): (WalletId, RowId),
        next: LedgerAccountId,
        (old, new): (Money, Money),
        movement: MovementId,
    ) -> Result<JournalId, Fault> {
        let old_account =
            LedgerAccountId::from_bytes(*account.as_bytes()).map_err(|_| damaged())?;
        let line = |account_id, side, amount| LedgerPostingLine {
            account_id,
            side,
            amount,
        };
        let left = self.institution(tx, "1400", old.currency()).await?;
        let mut lines = vec![
            line(old_account, LedgerSide::Debit, old),
            line(left, LedgerSide::Credit, old),
        ];
        if new.minor_units() != 0 {
            let right = self.institution(tx, "1400", new.currency()).await?;
            lines.push(line(right, LedgerSide::Debit, new));
            lines.push(line(next, LedgerSide::Credit, new));
        }
        let source = format!("r:{wallet}");
        let posting = LedgerPosting {
            source_key: Code::parse(&source).map_err(|_| damaged())?,
            movement_id: movement,
            rule: Code::parse("currency_replacement:1").map_err(|_| damaged())?,
            kind: Code::parse("currency_replacement").map_err(|_| damaged())?,
            reverses: None,
            business_date: None,
            value_date: None,
            lines,
            captures: Vec::new(),
        };
        Ok(self.ledger.post(tx, &PostRequest { posting }).await?.id)
    }

    /// The sums that prove a replacement, as far as it has come.
    ///
    /// # Errors
    /// The database.
    pub async fn replacement_proof(
        &self,
        tx: &mut Tx<'_>,
        from: Currency,
    ) -> Result<ReplacementProof, Fault> {
        let row = tx.optional::<Proof>((from.code(),)).await?;
        let (carried, old, new, rounded, remaining) = row.ok_or_else(damaged)?;
        let total = |text: Option<String>| {
            let text = text.ok_or_else(damaged)?;
            text.parse::<i128>().map_err(|_| damaged())
        };
        Ok(ReplacementProof {
            carried: carried.ok_or_else(damaged)?,
            old_total: total(old)?,
            new_total: total(new)?,
            rounded: total(rounded)?,
            remaining: remaining.ok_or_else(damaged)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::ratio;

    // Verifies: WAL-091.
    #[test]
    fn a_rate_of_whole_units_becomes_a_rate_of_minor_units() {
        assert_eq!(ratio("0.001", 2, 2), Some((1, 1000)));
        assert_eq!(ratio("1", 2, 0), Some((1, 100)));
        assert_eq!(ratio("1", 0, 3), Some((1000, 1)));
        assert_eq!(
            ratio("0.123456789012", 2, 3),
            Some((30_864_197_253, 25_000_000_000))
        );
        for bad in [
            "",
            "0",
            "-1",
            "1,5",
            ".5",
            "1.0000000000001",
            "9999999999999999999999",
        ] {
            assert_eq!(ratio(bad, 2, 2), None, "{bad}");
        }
    }
}
