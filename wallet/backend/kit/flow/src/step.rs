// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A stored step: what was asked of which part, under which key and with which content.

use std::fmt::Display;
use std::time::Duration;

use kit_db::{At, Cause, Context, DbError, Digest, Owner, Reason, Tx};
use kit_ids::Instant;
use kit_jobs::{Plan, Task, Trouble, add, find, report, settle, touch};

use crate::Settings;

/// Before the key of the entry that shows a step to staff while it goes on.
const LATE: &str = "late:";
/// A key of a job has at most 100 signs, those of [`LATE`] included.
const LONGEST_KEY: usize = 95;
const NO_ANSWER: Reason = Reason::new("no_answer");

/// A kind of step of a module: its name, the part that is asked and the operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    name: &'static str,
    part: &'static str,
    operation: &'static str,
}

impl Step {
    /// A step with the name of a job, for example `lending.PayOut`, asked of `engine` with the
    /// operation `movement.Submit`.
    ///
    /// # Panics
    /// For a name of another form, or a part or operation that is empty or holds a space; in a
    /// constant, while the program is built.
    #[must_use]
    pub const fn new(name: &'static str, part: &'static str, operation: &'static str) -> Self {
        let _ = Plan::new(name);
        assert!(is_word(part) && is_word(operation), "one word each");
        Self {
            name,
            part,
            operation,
        }
    }

    /// The plan of its job: a question after `flow.checkAfter`, then at intervals that grow up
    /// to `flow.checkMax`, without end.
    #[must_use]
    pub fn plan(&self, settings: Settings) -> Plan {
        Plan::new(self.name)
            .with_attempts(u32::MAX)
            .with_pace(settings.pace())
    }
}

const fn is_word(text: &str) -> bool {
    let mut rest = text.as_bytes();
    if rest.is_empty() {
        return false;
    }
    while let Some((sign, tail)) = rest.split_first() {
        if !sign.is_ascii_graphic() {
            return false;
        }
        rest = tail;
    }
    true
}

/// What [`begin`] found. Only for `New` and `Open` is the part asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use = "a step with other content must not be sent"]
pub enum Begun {
    /// The step is stored now.
    New,
    /// The same step is still open, for example after a second tap; it is shown as in progress.
    Open,
    /// The same step has ended.
    Ended,
    /// The key stands for another request; nothing may be sent.
    Differs,
}

/// Stores the step in the transaction of the change that needs it, before the part is asked.
/// The hash is that of the content which is sent; a repeat carries the same key and content.
///
/// # Errors
/// `NotAllowed` for a key of more than 95 signs or one that begins with `late:`, and every
/// `DbError` of the statements.
pub async fn begin<M: Owner>(
    tx: &mut Tx<'_>,
    module: M,
    step: &Step,
    settings: Settings,
    key: impl Display,
    hash: Digest,
    now: At,
) -> Result<Begun, DbError> {
    let key = key.to_string();
    if key.len() > LONGEST_KEY || key.starts_with(LATE) {
        return Err(DbError::NotAllowed);
    }
    let asked = format!("{} {}", step.part, step.operation);
    let mut content = hash.as_bytes().to_vec();
    content.extend_from_slice(&now.0.unix_millis().to_be_bytes());
    content.extend_from_slice(asked.as_bytes());
    let plan = step.plan(settings);
    let due = now.later(settings.check_after());
    if add(tx, module, &plan, &key, &content, due).await? {
        return Ok(Begun::New);
    }
    let Some((stored, done)) = find(tx, module, &plan, &key).await? else {
        return Ok(Begun::Ended);
    };
    let stored = Open::read(&key, &stored);
    let same = stored.is_some_and(|open| {
        open.hash == hash && open.part == step.part && open.operation == step.operation
    });
    Ok(match (same, done) {
        (false, _) => Begun::Differs,
        (true, true) => Begun::Ended,
        (true, false) => Begun::Open,
    })
}

/// Ends the step in the transaction that completes the record. Answers `true` to the first
/// only, so that the record is completed once, however many answers arrive.
///
/// # Errors
/// Every `DbError` of the statements.
pub async fn end<M: Owner>(
    tx: &mut Tx<'_>,
    module: M,
    step: &Step,
    key: impl Display,
) -> Result<bool, DbError> {
    let (plan, key) = (Plan::new(step.name), key.to_string());
    let first = settle(tx, module, &plan, &key).await?;
    settle(tx, module, &plan, format!("{LATE}{key}")).await?;
    Ok(first)
}

/// An open step as its job sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    key: String,
    hash: Digest,
    part: String,
    operation: String,
    since: At,
    content: Vec<u8>,
}

impl Open {
    /// The step of this task; nothing for a task that is no step.
    #[must_use]
    pub fn of(task: &Task) -> Option<Self> {
        let key = task.key().strip_prefix(LATE).unwrap_or(task.key());
        Self::read(key, task.content())
    }

    fn read(key: &str, content: &[u8]) -> Option<Self> {
        let (hash, rest) = content.split_first_chunk::<32>()?;
        let (since, asked) = rest.split_first_chunk::<8>()?;
        let (part, operation) = std::str::from_utf8(asked).ok()?.split_once(' ')?;
        let since = Instant::from_unix_millis(i64::from_be_bytes(*since)).ok()?;
        Some(Self {
            key: key.to_owned(),
            hash: Digest::new(*hash),
            part: part.to_owned(),
            operation: operation.to_owned(),
            since: At(since),
            content: content.to_vec(),
        })
    }

    /// The key under which the part was asked.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The part that was asked.
    #[must_use]
    pub fn part(&self) -> &str {
        &self.part
    }

    /// The operation.
    #[must_use]
    pub fn operation(&self) -> &str {
        &self.operation
    }

    /// Since when it is open.
    #[must_use]
    pub const fn since(&self) -> At {
        self.since
    }

    /// Whether content with this hash is what was asked; only then may it be sent again.
    #[must_use]
    pub fn carries(&self, hash: Digest) -> bool {
        self.hash == hash
    }
}

/// How the job of a step ends without a final answer: the step stays open and is asked again;
/// silence is never a failure. Once it has waited for `staff_after`, it also stands in the list
/// of failed jobs under `late:` and its key, from where staff can ask again.
pub async fn still_open<M: Owner>(
    ctx: &mut Context,
    module: M,
    step: &Step,
    open: &Open,
    staff_after: Duration,
    now: At,
) -> Trouble {
    if now < open.since.later(staff_after) {
        return Trouble::Again(NO_ANSWER);
    }
    let plan = Plan::new(step.name);
    let shown: Result<(), DbError> = ctx
        .transaction_boxed(Cause::job(step.name), |tx| {
            Box::pin(async move {
                if touch(tx, module, &plan, open.key()).await? {
                    let key = format!("{LATE}{}", open.key());
                    let reason = Reason::new("waits_too_long");
                    report(tx, module, &plan, key, &open.content, reason).await?;
                }
                Ok(())
            })
        })
        .await;
    match shown {
        Ok(()) => Trouble::Again(NO_ANSWER),
        Err(_) => Trouble::Again(Reason::new("database")),
    }
}
