// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Holds and postings of wallets in `native` mode: every one checks the wallet under its lock
//! and changes balances only through the ledger (WAL-020 to WAL-023, WAL-031, WAL-041).

use kit_contract::Code;
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{HoldId, Instant, JournalId, LedgerAccountId, MovementId, PartyId, WalletId};
use kit_money::Money;
use ledger::{
    CaptureHoldRequest, GetBalanceRequest, GetJournalRequest, HoldEnding, HoldPlacement, Intent,
    LedgerHoldCapture, LedgerHoldRelease, LedgerPosting, LedgerPostingLine, LedgerSide,
    PostRequest, ReleaseHoldRequest, StoredJournal,
};

use crate::moved::Paid;
use crate::queries::{
    AccountsOfWallets, CheckUse, FindHold, IsHolder, NoteHold, WalletsOfAccounts,
};
use crate::{Fault, WalletError, WalletHoldReason, WalletKind, WalletSides, Wallets};

/// Where one line of a posting stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// A wallet.
    Wallet(WalletId),
    /// Another account of the ledger. The account of a wallet is refused here.
    Account(LedgerAccountId),
}

/// One line of a posting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    /// Where it stands.
    pub place: Place,
    /// The side. A debit takes money out of a wallet.
    pub side: LedgerSide,
    /// The amount, above zero.
    pub amount: Money,
}

/// One consistent state of a wallet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Balance {
    /// The kind of the wallet.
    pub kind: WalletKind,
    /// What is booked.
    pub booked: Money,
    /// Sum of the active holds.
    pub held: Money,
    /// What can be used.
    pub available: Money,
    /// Sides on which it is blocked.
    pub blocked_sides: WalletSides,
    /// Time of the state.
    pub as_of: Instant,
}

/// What a payment does with one wallet.
pub(crate) struct Use {
    pub(crate) wallet: RowId,
    pub(crate) out: bool,
    pub(crate) into: bool,
}

/// The lines for the ledger, what they do with wallets and what the hold's wallet pays.
struct Resolved {
    lines: Vec<LedgerPostingLine>,
    uses: Vec<Use>,
}

fn refusal(word: &str, class: Option<String>) -> Fault {
    match (word, class.map(|class| Code::parse(&class))) {
        ("restricted", Some(Ok(reason_class))) => {
            WalletError::WalletRestricted { reason_class }.into()
        }
        ("pending", _) => Code::parse("confirmation").map_or(Fault::Damaged("code"), |missing| {
            WalletError::WalletPending {
                missing: vec![missing],
            }
            .into()
        }),
        ("approval", _) => WalletError::HolderApprovalMissing.into(),
        ("dormant", _) => WalletError::WalletDormant.into(),
        ("not_found", _) => Fault::not_found(),
        _ => Fault::Damaged("answer"),
    }
}

impl Wallets {
    /// Holds an amount for a movement; the hold ends only by a decision. The wallet is locked
    /// until the transaction ends, so a restriction comes wholly before or after (`WAL-030`).
    ///
    /// # Errors
    /// `WalletRestricted`, `WalletPending`, `HolderApprovalMissing`, `NotFound` and the
    /// refusals of the ledger.
    #[expect(clippy::too_many_arguments, reason = "the fields of PlaceHold")]
    pub async fn place_hold(
        &self,
        tx: &mut Tx<'_>,
        intent: &Intent,
        wallet: WalletId,
        amount: Money,
        movement_id: MovementId,
        reason: WalletHoldReason,
        expires_at: Instant,
        approved_by: &[PartyId],
    ) -> Result<HoldId, Fault> {
        if reason == WalletHoldReason::Order {
            return Err(Fault::invalid("reason_code"));
        }
        let row = self.find(tx, RowId::new(wallet.to_bytes())).await?;
        let debit = Use {
            wallet: row.id,
            out: true,
            into: false,
        };
        self.wallet_not_stopped(tx, wallet).await?;
        self.check(tx, &[debit], approved_by, true).await?;
        let account_id = LedgerAccountId::from_bytes(*row.account.as_bytes())
            .map_err(|_| Fault::Damaged("account"))?;
        let placement = HoldPlacement {
            account_id,
            amount,
            movement_id,
            expires_at,
            ending: HoldEnding::Decision,
        };
        let placed = self.ledger.place_hold(tx, intent, &placement).await?;
        let id = placed.hold.id;
        tx.optional::<NoteHold>((RowId::new(id.to_bytes()), row.id, reason.code()))
            .await?;
        self.keep_minimum(tx, &[Paid { wallet, amount }]).await?;
        self.moved(tx, &[wallet], Some(movement_id)).await?;
        Ok(id)
    }

    /// Books all lines or none. `posting.lines` and `captures` are given by `lines`.
    ///
    /// # Errors
    /// As for [`place_hold`](Self::place_hold), for every wallet of a line.
    pub async fn post(
        &self,
        tx: &mut Tx<'_>,
        intent: &Intent,
        mut posting: LedgerPosting,
        lines: &[Line],
        approved_by: &[PartyId],
    ) -> Result<StoredJournal, Fault> {
        let resolved = self.resolve(tx, lines, None).await?;
        let wallets = wallets_of(lines);
        for wallet in &wallets {
            self.wallet_not_stopped(tx, *wallet).await?;
        }
        self.check(tx, &resolved.uses, approved_by, true).await?;
        posting.lines = resolved.lines;
        posting.captures = Vec::new();
        posting.source_key = intent.key.clone();
        let journal = self.ledger.post(tx, &PostRequest { posting }).await?;
        self.keep_minimum(tx, &net_paid(lines, None)?).await?;
        self.moved(tx, &wallets, Some(journal.movement_id)).await?;
        Ok(journal)
    }

    /// Uses a hold: what the lines take out of its wallet is what is captured, so a restriction
    /// that came after the hold does not stop it (`WAL-031`). Receivers are checked.
    ///
    /// # Errors
    /// `NotFound`, the refusals for a receiver and those of the ledger.
    pub async fn capture_hold(
        &self,
        tx: &mut Tx<'_>,
        intent: &Intent,
        hold: HoldId,
        mut posting: LedgerPosting,
        lines: &[Line],
        release_rest: bool,
    ) -> Result<StoredJournal, Fault> {
        let payer = self.wallet_of(tx, hold).await?;
        let resolved = self.resolve(tx, lines, Some(payer)).await?;
        let amount = paid_by(lines, payer)?;
        let mut wallets = wallets_of(lines);
        wallets.push(payer);
        for wallet in &wallets {
            self.wallet_not_stopped(tx, *wallet).await?;
        }
        self.check(tx, &resolved.uses, &[], true).await?;
        posting.lines = resolved.lines;
        posting.captures = Vec::new();
        posting.source_key = intent.key.clone();
        let capture = LedgerHoldCapture {
            hold_id: hold,
            amount,
            release_rest,
        };
        let request = CaptureHoldRequest { capture, posting };
        let (_, journal) = self.ledger.capture_hold(tx, &request).await?;
        self.keep_minimum(tx, &net_paid(lines, Some(payer))?)
            .await?;
        self.moved(tx, &wallets, Some(journal.movement_id)).await?;
        Ok(journal)
    }

    /// Gives back a hold or a part of it. Restrictions do not stop this.
    ///
    /// # Errors
    /// `NotFound` for a hold of no wallet, and the refusals of the ledger.
    pub async fn release_hold(
        &self,
        tx: &mut Tx<'_>,
        intent: &Intent,
        hold_id: HoldId,
        amount: Option<Money>,
    ) -> Result<(), Fault> {
        let wallet = self.wallet_of(tx, hold_id).await?;
        self.wallet_not_stopped(tx, wallet).await?;
        let request = ReleaseHoldRequest {
            release: LedgerHoldRelease { hold_id, amount },
        };
        self.ledger.release_hold(tx, intent, &request).await?;
        self.moved(tx, &[wallet], None).await
    }

    /// Books the mirror of a whole journal that moved money of a wallet. Every wallet is
    /// checked as for a posting; no holder is asked. The ledger reverses a journal at most once.
    ///
    /// # Errors
    /// `NotFound` for a journal of no wallet, the refusals of a wallet and those of the ledger.
    pub async fn reverse(
        &self,
        tx: &mut Tx<'_>,
        intent: &Intent,
        journal_id: JournalId,
    ) -> Result<(StoredJournal, Vec<Line>), Fault> {
        let request = GetJournalRequest { journal_id };
        let original = self.ledger.get_journal(&mut *tx, &request).await?;
        let accounts: Vec<RowId> = original
            .lines
            .iter()
            .map(|line| RowId::new(line.account_id.to_bytes()))
            .collect();
        let found = tx.all::<WalletsOfAccounts>((&accounts,)).await?;
        if found.is_empty() {
            return Err(Fault::not_found());
        }
        let mut lines = Vec::with_capacity(original.lines.len());
        for line in &original.lines {
            let account = Some(RowId::new(line.account_id.to_bytes()));
            let place = match found.iter().find(|(_, of)| *of == account) {
                Some((wallet, _)) => Place::Wallet(
                    WalletId::from_bytes(*wallet.as_bytes()).map_err(|_| Fault::Damaged("id"))?,
                ),
                None => Place::Account(line.account_id),
            };
            let side = match line.side {
                LedgerSide::Debit => LedgerSide::Credit,
                LedgerSide::Credit => LedgerSide::Debit,
            };
            lines.push(Line {
                place,
                side,
                amount: line.amount,
            });
        }
        let resolved = self.resolve(tx, &lines, None).await?;
        let wallets = wallets_of(&lines);
        for wallet in &wallets {
            self.wallet_not_stopped(tx, *wallet).await?;
        }
        self.check(tx, &resolved.uses, &[], false).await?;
        let kind = Code::parse("reversal").map_err(|_| Fault::Damaged("code"))?;
        let posting = LedgerPosting {
            source_key: intent.key.clone(),
            movement_id: original.movement_id,
            rule: Code::parse("reversal:1").map_err(|_| Fault::Damaged("code"))?,
            kind,
            reverses: Some(journal_id),
            business_date: None,
            value_date: None,
            lines: resolved.lines,
            captures: Vec::new(),
        };
        let journal = self.ledger.post(tx, &PostRequest { posting }).await?;
        self.keep_minimum(tx, &net_paid(&lines, None)?).await?;
        self.moved(tx, &wallets, Some(journal.movement_id)).await?;
        Ok((journal, lines))
    }

    /// Booked, held and available amount and blocked sides, from one transaction (`WAL-021`).
    ///
    /// # Errors
    /// `NotFound`.
    pub async fn balance(&self, tx: &mut Tx<'_>, wallet: WalletId) -> Result<Balance, Fault> {
        let row = self.find(tx, RowId::new(wallet.to_bytes())).await?;
        let account_id = LedgerAccountId::from_bytes(*row.account.as_bytes())
            .map_err(|_| Fault::Damaged("account"))?;
        let request = GetBalanceRequest { account_id };
        let balance = self.ledger.get_balance(&mut *tx, &request).await?.balance;
        let sides = self.blocked_sides(tx, row.id).await?;
        Ok(Balance {
            kind: WalletKind::of(&row.kind).ok_or(Fault::Damaged("kind"))?,
            booked: balance.booked,
            held: balance.held,
            available: balance.available,
            blocked_sides: sides.ok_or(Fault::Damaged("sides"))?,
            as_of: balance.as_of,
        })
    }

    /// The number of a wallet.
    ///
    /// # Errors
    /// `NotFound`.
    pub async fn number(&self, tx: &mut Tx<'_>, wallet: WalletId) -> Result<String, Fault> {
        let row = self.find(tx, RowId::new(wallet.to_bytes())).await?;
        Ok(row.number)
    }

    /// The balance for a person: who holds no active place sees the same as for a wallet that
    /// does not exist (`WAL-011`).
    ///
    /// # Errors
    /// `NotFound`.
    pub async fn balance_for(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        wallet: WalletId,
    ) -> Result<Balance, Fault> {
        let id = RowId::new(wallet.to_bytes());
        let held = tx.optional::<IsHolder>((id, &party.to_string())).await?;
        if held.is_none() {
            return Err(Fault::not_found());
        }
        self.balance(tx, wallet).await
    }

    /// Locks and checks the wallets. Nothing passes without this: a repeat of a change is
    /// answered by the stored answer of its key before it comes here.
    pub(crate) async fn check(
        &self,
        tx: &mut Tx<'_>,
        uses: &[Use],
        approved_by: &[PartyId],
        holders: bool,
    ) -> Result<(), Fault> {
        if uses.is_empty() {
            return Ok(());
        }
        let wallets: Vec<RowId> = uses.iter().map(|one| one.wallet).collect();
        let out: Vec<bool> = uses.iter().map(|one| one.out).collect();
        let into: Vec<bool> = uses.iter().map(|one| one.into).collect();
        let approvers: Vec<String> = approved_by.iter().map(ToString::to_string).collect();
        let answer = tx
            .optional::<CheckUse>((&wallets, &out, &into, &approvers, holders))
            .await?;
        match answer {
            Some((word, _)) if word == "done" => Ok(()),
            Some((word, class)) => Err(refusal(&word, class)),
            None => Err(Fault::Damaged("answer")),
        }
    }

    pub(crate) async fn wallet_of(&self, tx: &mut Tx<'_>, hold: HoldId) -> Result<WalletId, Fault> {
        let found = tx
            .optional::<FindHold>((RowId::new(hold.to_bytes()),))
            .await?;
        let (wallet, reason) = found.ok_or_else(Fault::not_found)?;
        // What an order holds is given back by lifting the restriction and in no other way.
        if reason == WalletHoldReason::Order.code() {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        WalletId::from_bytes(*wallet.as_bytes()).map_err(|_| Fault::Damaged("id"))
    }

    /// Turns the lines into lines of accounts. The wallet of a captured hold is not checked for
    /// what it pays.
    async fn resolve(
        &self,
        tx: &mut Tx<'_>,
        lines: &[Line],
        payer: Option<WalletId>,
    ) -> Result<Resolved, Fault> {
        let mut resolved = Resolved {
            lines: Vec::new(),
            uses: Vec::new(),
        };
        let mut others = Vec::new();
        for line in lines {
            let account_id = match line.place {
                Place::Account(account) => {
                    others.push(RowId::new(account.to_bytes()));
                    account
                }
                Place::Wallet(wallet) => {
                    let row = self.find(tx, RowId::new(wallet.to_bytes())).await?;
                    let out = line.side == LedgerSide::Debit;
                    if !(out && payer == Some(wallet)) {
                        resolved.uses.push(Use {
                            wallet: row.id,
                            out,
                            into: !out,
                        });
                    }
                    LedgerAccountId::from_bytes(*row.account.as_bytes())
                        .map_err(|_| Fault::Damaged("account"))?
                }
            };
            resolved.lines.push(LedgerPostingLine {
                account_id,
                side: line.side,
                amount: line.amount,
            });
        }
        if !others.is_empty() && !tx.all::<AccountsOfWallets>((&others,)).await?.is_empty() {
            return Err(Fault::invalid("lines"));
        }
        Ok(resolved)
    }
}

/// What the lines take out of this wallet.
fn paid_by(lines: &[Line], wallet: WalletId) -> Result<Money, Fault> {
    let mut total: Option<Money> = None;
    for line in lines {
        if line.place == Place::Wallet(wallet) && line.side == LedgerSide::Debit {
            total = Some(match total {
                None => line.amount,
                Some(sum) => {
                    let units = sum.minor_units().checked_add(line.amount.minor_units());
                    let same = sum.currency() == line.amount.currency();
                    let units = units
                        .filter(|_| same)
                        .ok_or_else(|| Fault::invalid("lines"))?;
                    Money::new(sum.currency(), units)
                }
            });
        }
    }
    total.ok_or_else(|| Fault::invalid("lines"))
}

/// Every wallet that a line names.
fn wallets_of(lines: &[Line]) -> Vec<WalletId> {
    let wallet = |line: &Line| match line.place {
        Place::Wallet(wallet) => Some(wallet),
        Place::Account(_) => None,
    };
    let mut all: Vec<WalletId> = lines.iter().filter_map(wallet).collect();
    all.sort_unstable_by_key(|one| one.to_bytes());
    all.dedup();
    all
}

/// What the lines take out of each wallet, less what they give it; not the payer of a hold,
/// whose money was checked when it was held.
fn net_paid(lines: &[Line], payer: Option<WalletId>) -> Result<Vec<Paid>, Fault> {
    let mut all = Vec::new();
    for wallet in wallets_of(lines) {
        let mine = |line: &&Line| line.place == Place::Wallet(wallet);
        let mut units = 0_i64;
        let mut currency = None;
        for line in lines.iter().filter(mine) {
            let amount = line.amount.minor_units();
            let next = match line.side {
                LedgerSide::Debit => units.checked_add(amount),
                LedgerSide::Credit => units.checked_sub(amount),
            };
            units = next.ok_or_else(|| Fault::invalid("lines"))?;
            currency = Some(line.amount.currency());
        }
        if let Some(currency) = currency
            && units > 0
            && payer != Some(wallet)
        {
            let amount = Money::new(currency, units);
            all.push(Paid { wallet, amount });
        }
    }
    Ok(all)
}
