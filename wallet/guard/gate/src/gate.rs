// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of one request: registered form, proofs, the one use of each permit with number,
//! amount and stop orders in the database, sending, and the record before the answer.

use core::future::Future;
use std::sync::Arc;
use std::time::Duration;

use deadpool_postgres::Pool;
use proofs::{
    Algorithm, Common, Draft, GateAnswer, GateResult, Hash, Instant, Permitted, Restriction, Scope,
    ServiceLevel, Stop, StopAction, Text, Word as _,
};
use tokio_postgres::types::ToSql;

use crate::lines::{self, Read, Taken};
use crate::register::{Operation, Registration};
use crate::staff;
use crate::wire::{answered, recorded, records, routed, status};
use crate::{
    Answer, Clock, Installation, KeyService, Message, Outbound, Proof, Refusal, Reply, Secret,
    StaffSignature, Transport,
};

/// How long one step on the database or the key service may take.
const DEADLINE: Duration = Duration::from_secs(4);
/// How long the external system may take.
const OUTSIDE: Duration = Duration::from_secs(20);
/// How long a gate statement lives.
const LIFE: u64 = 300_000;

/// One instance of the gate of one system. All that instances share is the database.
pub struct Gate<K, T, C> {
    pool: Pool,
    installation: Installation,
    keys: K,
    transport: T,
    clock: C,
    registered: tokio::sync::RwLock<Option<Arc<Registration>>>,
}

/// A request that has passed every check, before anything is taken.
struct Checked<'a> {
    registration: &'a Registration,
    operation: &'a Operation,
    lines: Vec<Permitted<Read>>,
    taken: Taken,
    /// Method, path, headers and body, as they are recorded.
    request: Vec<u8>,
    sealed: Option<Vec<u8>>,
}

/// What does not end in time is unavailable.
async fn within<T>(work: impl Future<Output = Option<T>>) -> Result<T, Refusal> {
    let done = tokio::time::timeout(DEADLINE, work).await;
    done.ok().flatten().ok_or(Refusal::Unavailable)
}

fn millis(at: Instant) -> Result<i64, Refusal> {
    i64::try_from(at.as_millis()).map_err(|_| Refusal::Unavailable)
}

impl<K: KeyService, T: Transport, C: Clock> Gate<K, T, C> {
    /// An instance without a registration: it refuses everything. The pool signs in as
    /// `wallet_gate`.
    #[must_use]
    pub fn new(pool: Pool, installation: Installation, keys: K, transport: T, clock: C) -> Self {
        Self {
            pool,
            installation,
            keys,
            transport,
            clock,
            registered: tokio::sync::RwLock::default(),
        }
    }

    /// One statement on the database that answers one row.
    async fn one<R: for<'a> tokio_postgres::types::FromSql<'a>>(
        &self,
        query: &str,
        values: &[&(dyn ToSql + Sync)],
    ) -> Result<R, Refusal> {
        within(async {
            let client = self.pool.get().await.ok()?;
            let row = client.query_one(query, values).await.ok()?;
            row.try_get(0).ok()
        })
        .await
    }

    /// One statement on the database that answers nothing.
    async fn run(&self, query: &str, values: &[&(dyn ToSql + Sync)]) -> Result<(), Refusal> {
        within(async {
            let client = self.pool.get().await.ok()?;
            client.execute(query, values).await.ok()
        })
        .await
        .map(|_| ())
    }

    /// Takes the registration with the signatures of two staff. A version below the one that
    /// this gate has had is refused.
    ///
    /// # Errors
    /// [`Refusal::NotRegistered`]; [`Refusal::Unavailable`].
    pub async fn register(
        &self,
        registration: &[u8],
        signatures: &[StaffSignature],
    ) -> Result<(), Refusal> {
        let read = Registration::read(registration).ok_or(Refusal::NotRegistered)?;
        if read.system != self.installation.system {
            return Err(Refusal::NotRegistered);
        }
        let content = Hash::of(registration).as_bytes().to_vec();
        let had = "SELECT EXISTS (SELECT FROM gate.head WHERE version = $1 AND digest = $2)";
        let had: bool = self.one(had, &[&read.version, &content]).await?;
        let now = (!had).then(|| self.clock.now());
        if !staff::two_signed(&self.installation, signatures, registration, now) {
            return Err(Refusal::NotRegistered);
        }
        let take = "SELECT gate.register($1, $2)";
        let taken: bool = self.one(take, &[&read.version, &content]).await?;
        if !taken {
            return Err(Refusal::NotRegistered);
        }
        *self.registered.write().await = Some(Arc::new(read));
        Ok(())
    }

    /// Takes a stop order of the watch. An order that lifts is counted and lifts nothing here:
    /// the gate cannot check its proofs.
    ///
    /// # Errors
    /// [`Refusal::NotAllowed`] for what the watch has not signed; [`Refusal::Unavailable`].
    pub async fn put_stop(&self, caller: &str, statement: &str) -> Result<(), Refusal> {
        let watch = &self.installation.watch;
        let now = self.clock.now();
        let stop = (caller == watch.identity)
            .then(|| lines::open::<Stop>(&self.installation, watch, statement, now))
            .flatten()
            .ok_or(Refusal::NotAllowed)?;
        let body = stop.body();
        let (scope, holds) = match &body.action {
            StopAction::Restrict(order) => {
                let open = order.scope == Scope::Cell
                    && order.restriction != Restriction::Stop
                    && order.level == Some(ServiceLevel::Normal);
                (&order.scope, !open)
            }
            StopAction::Lift(order) => (&order.scope, false),
        };
        let unknown = matches!(scope, Scope::Key(_) | Scope::Release(_) | Scope::Module(_));
        let n = i64::try_from(body.n).map_err(|_| Refusal::NotAllowed)?;
        let until = body.until.map(millis).transpose()?;
        let made = millis(stop.common().iat)?;
        let query = "SELECT gate.put_stop($1, $2, $3, $4, $5, $6, $7)";
        let what = scope.write();
        let values: [&(dyn ToSql + Sync); 7] =
            [&n, &statement, &what, &holds, &unknown, &until, &made];
        let same: bool = self.one(query, &values).await?;
        same.then_some(()).ok_or(Refusal::NotAllowed)
    }

    /// Checks the finished message and sends exactly it, once.
    ///
    /// # Errors
    /// A [`Refusal`]. Only after [`Refusal::OutcomeUnknown`] may something have left.
    pub async fn send(
        &self,
        caller: &str,
        message: &Message,
        proofs: &[Proof],
    ) -> Result<Answer, Refusal> {
        let result = self.pass(caller, message, proofs).await;
        if let Err(refusal) = &result
            && refusal.is_alarm()
        {
            let at = millis(self.clock.now())?;
            let query = "SELECT gate.raise_alarm($1, $2)";
            self.run(query, &[&refusal.reason(), &at]).await?;
        }
        result
    }

    async fn pass(
        &self,
        caller: &str,
        message: &Message,
        proofs: &[Proof],
    ) -> Result<Answer, Refusal> {
        if caller != self.installation.connector {
            return Err(Refusal::NotAllowed);
        }
        let registration = self.registered.read().await.clone();
        let registration = registration.ok_or(Refusal::NotRegistered)?;
        let checked = self.check(&registration, message, proofs).await?;
        let secret = within(self.keys.credential(&registration.system)).await?;
        if secret.expose().is_empty() {
            return Err(Refusal::Unavailable);
        }
        self.take(&checked).await?;
        // A stop or the end of a permit that came since the check.
        if let Err(refusal) = self.still(&checked).await {
            self.finish(&checked.taken.permits, "unsent").await?;
            return Err(refusal);
        }
        let request = Outbound {
            address: &registration.address,
            method: &checked.operation.method,
            path: &checked.operation.path,
            headers: &message.headers,
            credential_header: &registration.credential_header,
            credential: &secret,
            body: &message.body,
        };
        let sent_at = self.clock.now();
        let sending = tokio::time::timeout(OUTSIDE, self.transport.send(request));
        let reply = sending.await.ok().flatten();
        // From here on a fault says nothing about the outcome.
        self.close(&checked, reply, &secret, sent_at)
            .await
            .map_err(|_| Refusal::OutcomeUnknown)
    }

    /// The registered form, and for money one proof for each payment that fits it.
    async fn check<'a>(
        &self,
        registration: &'a Registration,
        message: &Message,
        proofs: &[Proof],
    ) -> Result<Checked<'a>, Refusal> {
        let operation = registration
            .operations
            .iter()
            .find(|one| one.name.as_str() == message.operation)
            .ok_or(Refusal::NotRegistered)?;
        if !routed(operation, message) {
            return Err(Refusal::NotRegistered);
        }
        let records = records(operation, &message.body).ok_or(Refusal::Message)?;
        let money = lines::carries_money(operation, &records)?;
        let needed = if money { records.len() } else { 0 };
        if proofs.len() != needed {
            return Err(Refusal::PermitInvalid);
        }
        let now = self.clock.now();
        let mut taken = Taken::new(&self.installation);
        let mut checked = Vec::new();
        for (record, proof) in records.iter().zip(proofs) {
            let line = lines::line(&self.installation, operation, record, proof, now)?;
            taken.add(&line)?;
            checked.push(line);
        }
        let request = recorded(message);
        let sealed = if operation.hash_only {
            None
        } else {
            Some(within(self.keys.seal_for_watch(&request)).await?)
        };
        Ok(Checked {
            registration,
            operation,
            lines: checked,
            taken,
            request,
            sealed,
        })
    }

    /// The one use of each permit, the minute and the stop orders, in one step that is kept
    /// before anything leaves.
    async fn take(&self, checked: &Checked<'_>) -> Result<(), Refusal> {
        let (operation, taken) = (checked.operation, &checked.taken);
        let now = self.clock.now();
        let made = millis(taken.made.unwrap_or(now))?;
        let query = "SELECT gate.take($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)";
        let values: [&(dyn ToSql + Sync); 13] = [
            &checked.registration.version,
            &operation.name.as_str(),
            &millis(now)?,
            &made,
            &operation.most_count,
            &operation.most_amount,
            &taken.scopes,
            &taken.permits,
            &taken.hashes,
            &taken.instructions,
            &taken.keys,
            &taken.amounts,
            &taken.currencies,
        ];
        match self.one::<String>(query, &values).await?.as_str() {
            "ok" => Ok(()),
            "used" => Err(Refusal::AlreadyUsed),
            "unknown" => Err(Refusal::OutcomeUnknown),
            "stopped" => Err(Refusal::Stopped),
            "rate" => Err(Refusal::Rate),
            "old" => Err(Refusal::NotRegistered),
            _ => Err(Refusal::Unavailable),
        }
    }

    async fn still(&self, checked: &Checked<'_>) -> Result<(), Refusal> {
        let now = self.clock.now();
        let made = millis(checked.taken.made.unwrap_or(now))?;
        let query = "SELECT gate.held($1, $2, $3)";
        let values: [&(dyn ToSql + Sync); 3] = [&checked.taken.scopes, &millis(now)?, &made];
        if self.one::<bool>(query, &values).await? {
            return Err(Refusal::Stopped);
        }
        let ended = checked
            .lines
            .iter()
            .any(|line| now >= line.instruction().body().not_after);
        if ended {
            Err(Refusal::PermitInvalid)
        } else {
            Ok(())
        }
    }

    async fn finish(&self, permits: &[String], state: &str) -> Result<(), Refusal> {
        let query = "SELECT gate.finish($1, $2)";
        self.run(query, &[&permits, &state]).await
    }

    /// Signs what went out and came in and keeps it, and only then gives the answer.
    async fn close(
        &self,
        checked: &Checked<'_>,
        reply: Option<Reply>,
        secret: &Secret,
        sent_at: Instant,
    ) -> Result<Answer, Refusal> {
        // A redirect is neither followed nor taken as an answer.
        let reply = reply.filter(|one| !(300..400).contains(&one.code));
        let got = reply.as_ref().map(answered);
        let status = reply
            .as_ref()
            .and_then(|one| status(checked.operation, one));
        let result = match (&got, status) {
            (Some(got), Some(status)) => GateResult::Answered(GateAnswer {
                answer_hash: Hash::of(got),
                status,
                answered_at: self.clock.now(),
            }),
            _ => GateResult::NoAnswer,
        };
        let mut statements = Vec::new();
        for line in &checked.lines {
            statements.push(self.statement(line, checked, &result, sent_at).await?);
        }
        // A credential that comes back is neither passed on nor kept.
        let echoed = got.as_deref().is_some_and(|bytes| secret.stands_in(bytes));
        let sealed = match &got {
            Some(bytes) if !echoed && !checked.operation.hash_only => {
                Some(within(self.keys.seal_for_watch(bytes)).await?)
            }
            _ => None,
        };
        self.keep(checked, &statements, (got.as_deref(), sealed), sent_at)
            .await?;
        if echoed {
            let query = "SELECT gate.raise_alarm($1, $2)";
            let values: [&(dyn ToSql + Sync); 2] = [&"CREDENTIAL_IN_ANSWER", &millis(sent_at)?];
            self.run(query, &values).await?;
        }
        let state = match result {
            GateResult::Answered(_) => "answered",
            GateResult::NoAnswer => "no_answer",
        };
        self.finish(&checked.taken.permits, state).await?;
        Ok(Answer {
            reply: reply.filter(|_| !echoed),
            statements,
        })
    }

    async fn keep(
        &self,
        checked: &Checked<'_>,
        statements: &[String],
        (got, sealed_got): (Option<&[u8]>, Option<Vec<u8>>),
        sent_at: Instant,
    ) -> Result<(), Refusal> {
        let size = |bytes: &[u8]| i64::try_from(bytes.len()).map_err(|_| Refusal::Unavailable);
        let hashed = Hash::of(&checked.request);
        let query = "SELECT gate.keep($1, $2, $3, $4, $5, $6, $7, $8, $9)";
        let values: [&(dyn ToSql + Sync); 9] = [
            &checked.operation.name.as_str(),
            &millis(sent_at)?,
            &statements,
            &checked.sealed,
            &size(&checked.request)?,
            &hashed.as_bytes().as_slice(),
            &sealed_got,
            &got.map(size).transpose()?,
            &got.map(|bytes| Hash::of(bytes).as_bytes().to_vec()),
        ];
        self.run(query, &values).await
    }

    async fn statement(
        &self,
        line: &Permitted<Read>,
        checked: &Checked<'_>,
        result: &GateResult,
        sent_at: Instant,
    ) -> Result<String, Refusal> {
        const FAULT: Refusal = Refusal::Unavailable;
        let here = &self.installation;
        let text = |value: &str| Text::read(value).map_err(|_| FAULT);
        let now = self.clock.now();
        let jti = line.permit().common().jti.as_str();
        let common = Common {
            iss: text(&here.identity)?,
            aud: vec![
                text(&here.engine.identity)?,
                text(&here.guard.identity)?,
                text(&here.watch.identity)?,
            ],
            cell: here.cell.clone(),
            env: here.env,
            iat: now,
            exp: Instant::from_millis(now.as_millis().saturating_add(LIFE)).map_err(|_| FAULT)?,
            jti: text(&format!("gate-{jti}"))?,
        };
        let body = proofs::Gate {
            result: result.clone(),
            instruction: line.instruction().hash(),
            permit: line.permit().hash(),
            request_hash: Hash::of(&checked.request),
            sent_at,
        };
        let draft =
            Draft::new(Algorithm::Es256, self.keys.key_id(), &common, &body).map_err(|_| FAULT)?;
        let signature = within(self.keys.sign(draft.bytes())).await?;
        let statement = draft.sign(&signature).map_err(|_| FAULT)?;
        Ok(statement.as_str().to_owned())
    }
}
