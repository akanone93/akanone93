// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Journals: one, or several changes together.

use kit_db::{RowId, Tx};
use kit_ids::{BusinessDate, JournalId};
use kit_money::Money;

use crate::queries::Post;
use crate::refusal::{Done, outcome};
use crate::source::Source;
use crate::stored::journal;
use crate::values::{Key, count, date, instant, money};
use crate::{
    Fault, Ledger, LedgerError, LedgerEvent, LedgerJournalPosted, LedgerPosting, LedgerPostingLine,
    PostRequest, StoredJournal, StoredLine,
};

/// The highest bound of `ledger.maxLines`. More never reaches the database.
const MOST: usize = 1000;

/// Outcome, account, available, journal, business date, value date, time, positions, balances.
type Answer = (
    String,
    Option<RowId>,
    Option<i64>,
    Option<RowId>,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<Vec<Option<i64>>>,
    Option<Vec<Option<i64>>>,
);

impl Ledger {
    /// Stores one balanced journal with the captures of holds that it uses, or nothing. The
    /// same `source_key` with the same content gets the stored journal again.
    ///
    /// The journal exists when the transaction of the caller is completed, not before.
    ///
    /// # Errors
    /// Every refusal of the ledger; `KeyReused` for a known key with other content; `NotFound`
    /// for an unknown hold or an unknown journal to reverse; `InvalidRequest` for lines that
    /// are fewer than two or not above zero, for captures that no line covers, for a reversal
    /// that does not mirror its journal and for a `value_date` outside the window.
    pub async fn post(
        &self,
        tx: &mut Tx<'_>,
        request: &PostRequest,
    ) -> Result<StoredJournal, Fault> {
        let accounts = accounts_of(&request.posting);
        self.lock_rows(tx, &accounts).await?;
        self.store(tx, &request.posting).await
    }

    /// Stores a journal whose accounts are locked.
    pub(crate) async fn store(
        &self,
        tx: &mut Tx<'_>,
        posting: &LedgerPosting,
    ) -> Result<StoredJournal, Fault> {
        check(posting)?;
        let settings = self.settings();
        let id = JournalId::new(&*self.clock, &*self.random);
        let codes = [
            posting.source_key.as_str(),
            posting.rule.as_str(),
            posting.kind.as_str(),
        ];
        let text = |date: BusinessDate| date.to_string();
        let expected = posting.business_date.map(text);
        let value = posting.value_date.map(text);
        let columns = Columns::of(posting);
        let answer = tx
            .optional::<Post>((
                id.row(),
                &codes,
                posting.movement_id.row(),
                posting.reverses.map(Key::row),
                expected.as_deref(),
                value.as_deref(),
                i32::from(settings.value_date_window()),
                i32::from(settings.max_lines()),
                &columns.accounts,
                &columns.sides,
                &columns.amounts,
                &columns.currencies,
                &columns.holds,
                &columns.uses,
                &columns.use_currencies,
                &columns.rests,
            ))
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        match outcome(&answer.0, answer.1, available(posting, &answer)?)? {
            Done::Before => {
                let found = answer.3.ok_or(Fault::Damaged("answer"))?;
                let stored = journal(&mut Source::Writing(tx), found).await?;
                stored.ok_or(Fault::Damaged("answer"))
            }
            Done::Now => {
                self.tell(tx, LedgerEvent::JournalPosted(posted(id, posting)))
                    .await?;
                stored(id, posting, &answer)
            }
        }
    }
}

/// The accounts of the lines. A hold that is used is on one of them, or is refused.
pub(crate) fn accounts_of(posting: &LedgerPosting) -> Vec<RowId> {
    let lines = posting.lines.iter().take(MOST);
    lines.map(|line| line.account_id.row()).collect()
}

/// What can be refused without the database and never belongs to a stored journal.
fn check(posting: &LedgerPosting) -> Result<(), Fault> {
    let kind = posting.kind.as_str();
    let word = kind.starts_with(|first: char| first.is_ascii_lowercase())
        && kind
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
    if posting.lines.len() > MOST {
        Err(Fault::Refused(LedgerError::TooManyLines))
    } else if posting.captures.len() > MOST {
        Err(Fault::invalid("captures"))
    } else if !word {
        Err(Fault::invalid("kind"))
    } else {
        Ok(())
    }
}

/// The parts of a posting as the arrays that the database takes.
struct Columns {
    accounts: Vec<RowId>,
    sides: Vec<&'static str>,
    amounts: Vec<i64>,
    currencies: Vec<&'static str>,
    holds: Vec<RowId>,
    uses: Vec<i64>,
    use_currencies: Vec<&'static str>,
    rests: Vec<bool>,
}

impl Columns {
    fn of(posting: &LedgerPosting) -> Self {
        let (lines, captures) = (&posting.lines, &posting.captures);
        let units = |amount: &Money| amount.minor_units();
        let unit = |amount: &Money| amount.currency().code();
        Self {
            accounts: lines.iter().map(|line| line.account_id.row()).collect(),
            sides: lines.iter().map(|line| line.side.code()).collect(),
            amounts: lines.iter().map(|line| units(&line.amount)).collect(),
            currencies: lines.iter().map(|line| unit(&line.amount)).collect(),
            holds: captures.iter().map(|one| one.hold_id.row()).collect(),
            uses: captures.iter().map(|one| units(&one.amount)).collect(),
            use_currencies: captures.iter().map(|one| unit(&one.amount)).collect(),
            rests: captures.iter().map(|one| one.release_rest).collect(),
        }
    }
}

/// The amount that a refusal names, in the currency of the account.
fn available(posting: &LedgerPosting, answer: &Answer) -> Result<Option<Money>, Fault> {
    let (Some(account), Some(units)) = (answer.1, answer.2) else {
        return Ok(None);
    };
    let of_account = |line: &&LedgerPostingLine| line.account_id.row() == account;
    let line = posting.lines.iter().find(of_account);
    let line = line.ok_or(Fault::Damaged("account of a refusal"))?;
    Ok(Some(Money::new(line.amount.currency(), units)))
}

fn posted(id: JournalId, posting: &LedgerPosting) -> LedgerJournalPosted {
    LedgerJournalPosted {
        journal_id: id,
        movement_id: posting.movement_id,
        kind: posting.kind.clone(),
        lines: posting.lines.clone(),
    }
}

fn stored(id: JournalId, posting: &LedgerPosting, answer: &Answer) -> Result<StoredJournal, Fault> {
    let missing = || Fault::Damaged("answer");
    let (_, _, _, _, business, value, at, positions, balances) = answer;
    let places = positions
        .iter()
        .flatten()
        .zip(balances.iter().flatten())
        .zip(&posting.lines)
        .zip(1_u32..);
    let lines: Vec<StoredLine> = places
        .map(|(((seq, balance), line), line_no)| {
            let unit = line.amount.currency().code();
            Ok(StoredLine {
                journal_id: id,
                line_no,
                account_id: line.account_id,
                side: line.side,
                amount: line.amount,
                account_seq: seq.map(count).transpose()?,
                balance_after: balance.map(|units| money(unit, units)).transpose()?,
            })
        })
        .collect::<Result<_, Fault>>()?;
    if lines.len() != posting.lines.len() {
        return Err(missing());
    }
    Ok(StoredJournal {
        id,
        source_key: posting.source_key.clone(),
        movement_id: posting.movement_id,
        rule: posting.rule.clone(),
        kind: posting.kind.clone(),
        reverses: posting.reverses,
        business_date: date(business.as_deref().ok_or_else(missing)?)?,
        value_date: date(value.as_deref().ok_or_else(missing)?)?,
        posted_at: instant(at.ok_or_else(missing)?)?,
        block_no: None,
        lines,
    })
}
