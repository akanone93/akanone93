// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Replay by proof (RCV-005, RCV-007). Each decision is stored before the engine gets the
//! movement, the engine stores it once under its key, and only then is it noted as applied: a
//! run that stops anywhere goes on where it stopped.

use std::collections::{BTreeMap, BTreeSet};

use tokio_postgres::{Client, Transaction};
use wallet_verify::Archive;
use wallet_verify::roots::Public;

use crate::books::Account;
use crate::changes::{Profile, Tracked, resolve};
use crate::judge::{Verdict, judge, restored};
use crate::model::Model;
use crate::ports::{Engine, Keyring, Outside, Restored, Trust};
use crate::witnessed::{self, Witnessed};
use crate::{Fault, db, losses};

/// The lock that one run holds, in its own database.
pub const LOCK: i64 = 4_007;
/// How many movements one transaction takes.
const BATCH: usize = 500;

/// The old archive, the new cell and what is around them.
pub struct Rebuild<'a, A, E, O, T> {
    /// The archive of the old cell.
    pub archive: &'a A,
    /// The public keys of the watch and of the second place, for the old cell.
    pub public: &'a Public,
    /// The number of the last root, as the second place names it.
    pub last_root: u64,
    /// The databases of the old cell, in the order in which they are read.
    pub databases: &'a [String],
    /// The new cell.
    pub new_cell: &'a str,
    /// The engine of the new cell, empty at the first start.
    pub engine: &'a E,
    /// Gates and statements.
    pub outside: &'a O,
    /// Keys.
    pub keys: &'a Keyring<T>,
    /// The exits whose statements show what has left.
    pub exits: &'a [String],
    /// The loss account `5400` of each currency, as `(currency, account)`.
    pub loss_accounts: &'a [(String, String)],
    /// The tables that hold values of persons.
    pub tracked: &'a [Tracked],
}

/// What a run has done so far.
#[derive(Debug, PartialEq, Eq)]
pub struct Summary {
    /// Movements that the engine holds again.
    pub applied: u64,
    /// Every movement that it does not hold, with the reason.
    pub open: Vec<(String, String)>,
    /// Losses of the institution that the engine holds.
    pub losses: u64,
    /// Persons to be asked at their next sign-in, with what was undone.
    pub ask: Vec<(String, String)>,
}

/// One decision, as it is stored.
struct Row {
    id: String,
    journal: Option<String>,
    decision: &'static str,
    reason: &'static str,
    proof: Option<String>,
    receiver: Option<String>,
}

fn row(id: &str, verdict: Verdict) -> Row {
    let mut receiver = None;
    let (journal, proof, decision, reason) = match verdict {
        Verdict::Apply {
            journal,
            proof,
            receiver: to,
        } => {
            receiver = to;
            (Some(journal), Some(proof), "apply", "")
        }
        Verdict::Left(why) => (None, None, "left", why),
        Verdict::Waiting => (None, None, "waiting", "not_stated_yet"),
    };
    Row {
        id: id.to_owned(),
        journal,
        decision,
        reason,
        proof,
        receiver,
    }
}

/// Stores the decisions; a proof that another movement has taken leaves this one out.
async fn store(state: &mut Client, model: &Model, mut rows: Vec<Row>) -> Result<(), Fault> {
    let tx = state.transaction().await.map_err(db)?;
    let (proofs, ids): (Vec<&str>, Vec<&str>) = rows
        .iter()
        .filter_map(|r| Some((r.proof.as_deref()?, r.id.as_str())))
        .unzip();
    let take = "INSERT INTO recovery.used_proof SELECT r, m::uuid \
                FROM unnest($1::text[], $2::text[]) AS t (r, m) ON CONFLICT DO NOTHING";
    tx.execute(take, &[&proofs, &ids]).await.map_err(db)?;
    let mine = "SELECT p.movement::text FROM recovery.used_proof p \
                JOIN unnest($1::text[], $2::text[]) AS t (r, m) \
                ON p.reference = t.r AND p.movement = t.m::uuid";
    let found = tx.query(mine, &[&proofs, &ids]).await.map_err(db)?;
    let mine: BTreeSet<String> = found.iter().map(|r| r.get(0)).collect();
    for row in &mut rows {
        if row.decision == "apply" && !mine.contains(&row.id) {
            (row.journal, row.decision, row.reason) = (None, "left", "proof_used");
        }
    }
    let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
    let journals: Vec<Option<&str>> = rows.iter().map(|r| r.journal.as_deref()).collect();
    let decisions: Vec<&str> = rows.iter().map(|r| r.decision).collect();
    let reasons: Vec<&str> = rows.iter().map(|r| r.reason).collect();
    let sql = "INSERT INTO recovery.movement (id, journal, decision, reason) \
               SELECT i::uuid, j::uuid, d, r FROM unnest($1::text[], $2::text[], $3::text[], $4::text[]) \
               AS t (i, j, d, r) ON CONFLICT (id) DO UPDATE SET journal = excluded.journal, \
               decision = excluded.decision, reason = excluded.reason \
               WHERE recovery.movement.decision = 'waiting'";
    tx.execute(sql, &[&ids, &journals, &decisions, &reasons])
        .await
        .map_err(db)?;
    note_exits(&tx, model, &rows).await?;
    tx.commit().await.map_err(db)
}

/// What the applied movements may have sent out, with the receiver that was confirmed.
async fn note_exits(tx: &Transaction<'_>, model: &Model, rows: &[Row]) -> Result<(), Fault> {
    let (mut ids, mut receivers, mut amounts, mut currencies) = (vec![], vec![], vec![], vec![]);
    for row in rows.iter().filter(|r| r.decision == "apply") {
        let (Some(to), Some(m)) = (&row.receiver, model.movements.get(&row.id)) else {
            continue;
        };
        ids.push(row.id.as_str());
        receivers.push(to.as_str());
        amounts.push(i64::try_from(m.amount).map_err(|_| Fault::Form)?);
        currencies.push(m.currency.as_str());
    }
    let sql = "INSERT INTO recovery.exit_movement SELECT m::uuid, r, a, c \
               FROM unnest($1::text[], $2::text[], $3::bigint[], $4::text[]) AS t (m, r, a, c) \
               ON CONFLICT DO NOTHING";
    tx.execute(sql, &[&ids, &receivers, &amounts, &currencies])
        .await
        .map_err(db)?;
    Ok(())
}

impl<A: Archive, E: Engine, O: Outside, T: Trust> Rebuild<'_, A, E, O, T> {
    /// Replays everything that the archive holds and that has a proof. It can be run again after
    /// any stop, and applies nothing twice.
    ///
    /// # Errors
    /// [`Fault::Busy`] while another run holds the rebuild, [`Fault::Archive`] for an archive that
    /// does not fit, [`Fault::Differs`] for another run or an engine that is not the one of this
    /// run, and the faults of the ports.
    pub async fn replay(&self, state: &mut Client) -> Result<Summary, Fault> {
        let lock = "SELECT pg_try_advisory_lock($1)";
        let row = state.query_one(lock, &[&LOCK]).await.map_err(db)?;
        if !row.get::<_, bool>(0) {
            return Err(Fault::Busy);
        }
        let result = self.locked(state).await;
        let unlock = "SELECT pg_advisory_unlock($1)";
        state.query_one(unlock, &[&LOCK]).await.map_err(db)?;
        result
    }

    /// Reads the archive and notes what this run is. A run that was begun goes on only for the
    /// same cells and with the same or a newer root of the same chain.
    async fn begin(&self, state: &Client) -> Result<Witnessed, Fault> {
        // An open cell is in use: nothing of the old one is put into it any more.
        let open = "SELECT 1 FROM recovery.cell_open";
        if state.query_opt(open, &[]).await.map_err(db)?.is_some() {
            return Err(Fault::Closed);
        }
        let witnessed = witnessed::read(self.archive, self.public, self.last_root, self.databases)?;
        let cell = proofs::Word::write(&self.public.watch.0.cell);
        let root = i64::try_from(witnessed.root).map_err(|_| Fault::Form)?;
        let hash = witnessed.root_hash.as_bytes().as_slice();
        let insert = "INSERT INTO recovery.run (cell, new_cell, root, root_hash) \
                      VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING";
        let values: [&(dyn tokio_postgres::types::ToSql + Sync); 4] =
            [&cell, &self.new_cell, &root, &hash];
        state.execute(insert, &values).await.map_err(db)?;
        let query = "SELECT cell, new_cell, root, root_hash FROM recovery.run";
        let run = state.query_one(query, &[]).await.map_err(db)?;
        let begun = u64::try_from(run.get::<_, i64>(2)).map_err(|_| Fault::Form)?;
        let same = run.get::<_, String>(0) == cell
            && run.get::<_, String>(1) == self.new_cell
            && begun <= witnessed.root
            && witnessed::root_hash(self.archive, begun)?
                .as_bytes()
                .as_slice()
                == run.get::<_, Vec<u8>>(3);
        if !same {
            return Err(Fault::Differs);
        }
        Ok(witnessed)
    }

    /// An engine that holds what this run has not decided is not the empty engine of this run.
    async fn ours(&self, state: &Client) -> Result<(), Fault> {
        let sql = "SELECT 'movement/' || id::text FROM recovery.movement WHERE decision = 'apply'";
        let rows = state.query(sql, &[]).await.map_err(db)?;
        let mut decided: BTreeSet<String> = rows.iter().map(|r| r.get(0)).collect();
        let sql = "SELECT reference FROM recovery.loss";
        let rows = state.query(sql, &[]).await.map_err(db)?;
        decided.extend(rows.iter().map(|r| losses::key(r.get(0))));
        let held = self.engine.held().await?;
        if held.iter().all(|key| decided.contains(key)) {
            Ok(())
        } else {
            Err(Fault::Differs)
        }
    }

    async fn locked(&self, state: &mut Client) -> Result<Summary, Fault> {
        let witnessed = self.begin(state).await?;
        self.ours(state).await?;
        let model = Model::of(&witnessed.changes);
        self.open_accounts(state, &model).await?;
        for chunk in model.booked.chunks(BATCH) {
            self.batch(state, &model, chunk).await?;
        }
        let (exits, accounts) = (self.exits, self.loss_accounts);
        losses::book(state, self.engine, self.outside, exits, accounts).await?;
        self.persons(state, &witnessed).await?;
        summary(state).await
    }

    /// Opens the accounts of the old cell and the loss accounts, which are new and nobody's.
    async fn open_accounts(&self, state: &Client, model: &Model) -> Result<(), Fault> {
        let old = model
            .accounts
            .iter()
            .map(|(id, (owner, currency))| (id.clone(), owner.clone(), currency.clone(), false));
        let loss = self.loss_accounts.iter();
        let loss = loss.map(|(currency, id)| (id.clone(), None, currency.clone(), true));
        let all: Vec<(String, Option<String>, String, bool)> = old.chain(loss).collect();
        let ids: Vec<&str> = all.iter().map(|a| a.0.as_str()).collect();
        let owners: Vec<Option<&str>> = all.iter().map(|a| a.1.as_deref()).collect();
        let currencies: Vec<&str> = all.iter().map(|a| a.2.as_str()).collect();
        let marks: Vec<bool> = all.iter().map(|a| a.3).collect();
        let sql = "INSERT INTO recovery.account SELECT i::uuid, o, c, l \
                   FROM unnest($1::text[], $2::text[], $3::text[], $4::bool[]) AS t (i, o, c, l) \
                   ON CONFLICT DO NOTHING";
        state
            .execute(sql, &[&ids, &owners, &currencies, &marks])
            .await
            .map_err(db)?;
        let accounts: Vec<Account> = all
            .into_iter()
            .map(|(id, owner, currency, _)| Account {
                id,
                owner,
                currency,
                balance: 0,
            })
            .collect();
        self.engine.open(&accounts).await
    }

    /// Sets the values of persons to what is proven and notes whom to ask.
    async fn persons(&self, state: &Client, witnessed: &Witnessed) -> Result<(), Fault> {
        let values = resolve(&witnessed.changes, self.tracked, self.keys)?;
        let asked: Vec<&Profile> = values.iter().filter(|v| v.ask).collect();
        let parties: Vec<&str> = asked.iter().map(|v| v.party.as_str()).collect();
        let what: Vec<&str> = asked.iter().map(|v| v.attribute.word()).collect();
        let sql = "INSERT INTO recovery.question SELECT p, a \
                   FROM unnest($1::text[], $2::text[]) AS t (p, a) ON CONFLICT DO NOTHING";
        state.execute(sql, &[&parties, &what]).await.map_err(db)?;
        self.engine.restore(&values).await
    }

    /// Judges what of this chunk is not decided, then hands over what is not applied.
    async fn batch(&self, state: &mut Client, model: &Model, ids: &[String]) -> Result<(), Fault> {
        let known = "SELECT id::text, journal::text, decision, applied FROM recovery.movement \
                     WHERE id = ANY ($1::text[]::uuid[])";
        let rows = state.query(known, &[&ids]).await.map_err(db)?;
        let decided: BTreeMap<String, String> = rows.iter().map(|r| (r.get(0), r.get(2))).collect();
        let mut new = Vec::new();
        for id in ids {
            if decided.get(id).is_none_or(|d| d == "waiting") {
                let verdict = judge(model, id, self.keys, self.outside).await?;
                new.push(row(id, verdict));
            }
        }
        store(state, model, new).await?;
        let rows = state.query(known, &[&ids]).await.map_err(db)?;
        let open: BTreeMap<String, String> = rows
            .iter()
            .filter(|r| r.get::<_, &str>(2) == "apply" && !r.get::<_, bool>(3))
            .map(|r| (r.get(0), r.get(1)))
            .collect();
        let batch: Option<Vec<Restored>> = ids
            .iter()
            .filter_map(|id| Some(restored(model, id, open.get(id)?)))
            .collect();
        self.hand(state, &batch.ok_or(Fault::Differs)?).await
    }

    async fn hand(&self, state: &Client, batch: &[Restored]) -> Result<(), Fault> {
        if batch.is_empty() {
            return Ok(());
        }
        let held = self.engine.apply(batch).await?;
        if held.len() != batch.len() {
            return Err(Fault::Port);
        }
        let done: Vec<&str> = batch
            .iter()
            .zip(held)
            .filter_map(|(m, held)| held.then_some(m.movement.as_str()))
            .collect();
        let sql = "UPDATE recovery.movement SET applied = true WHERE id = ANY ($1::text[]::uuid[])";
        state.execute(sql, &[&done]).await.map_err(db)?;
        Ok(())
    }
}

async fn summary(state: &Client) -> Result<Summary, Fault> {
    let count = "SELECT count(*) FROM recovery.movement WHERE applied";
    let applied: i64 = state.query_one(count, &[]).await.map_err(db)?.get(0);
    let open = "SELECT id::text, CASE decision WHEN 'apply' THEN 'engine_refused' ELSE reason END \
                FROM recovery.movement WHERE decision <> 'apply' OR NOT applied ORDER BY id";
    let rows = state.query(open, &[]).await.map_err(db)?;
    let count = "SELECT count(*) FROM recovery.loss WHERE applied";
    let losses: i64 = state.query_one(count, &[]).await.map_err(db)?.get(0);
    let asked = "SELECT party, attribute FROM recovery.question ORDER BY party, attribute";
    let asked = state.query(asked, &[]).await.map_err(db)?;
    Ok(Summary {
        applied: u64::try_from(applied).map_err(|_| Fault::Form)?,
        open: rows.iter().map(|r| (r.get(0), r.get(1))).collect(),
        losses: u64::try_from(losses).map_err(|_| Fault::Form)?,
        ask: asked.iter().map(|r| (r.get(0), r.get(1))).collect(),
    })
}
