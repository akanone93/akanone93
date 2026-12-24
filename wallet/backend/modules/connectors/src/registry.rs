// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The registration of each connector, what program and gate say about themselves, and the
//! health that follows from it (`CNX-001` to `CNX-006`).

use kit_contract::{Value, Wire};
use kit_db::{At, Cause, Context, IdempotencyKey, RowId, Tx};
use serde_json::json;

use crate::fault::Fault;
use crate::module::{CHECK_TIME, ConnectorModule};
use crate::outside::{Alarm, Description, HealthAnswer, HealthWord};
use crate::queries::{
    AddHealth, CredentialWait, DropOperations, FindRegistration, FindStatus, Hours,
    ListRoutesQuery, LockHealth, MainBlocked, PutOperations, PutRegistration, SetHealth, SetUse,
    Slow,
};
use crate::tell::tell;
use crate::{
    ConnectorError, ConnectorEvent, ConnectorHealthChanged, ConnectorHealthReason as Reason,
    ConnectorHealthState as State, ConnectorRoute, ConnectorStatus, ConnectorUse,
};

/// Whether an operation changes something outside, and whether money leaves with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationKind {
    /// Changes nothing.
    Reading,
    /// Changes something, without money.
    Effect,
    /// Lets money leave: needs instruction and permit.
    Value,
}

impl OperationKind {
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Reading => "reading",
            Self::Effect => "effect",
            Self::Value => "value",
        }
    }
}

/// One operation as manifest and document cover it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationSpec {
    /// Name of the contract.
    pub name: String,
    /// What it does.
    pub kind: OperationKind,
    /// Whether the connector is closed when its breaker opens.
    pub main: bool,
    /// How an unknown outcome is found out: `supported`, `reversal` or `statement_only`.
    pub enquiry: &'static str,
    /// Whether it needs a consent.
    pub consent: bool,
    /// Registered purposes; none with money.
    pub purposes: Vec<String>,
    /// Requests without money for a minute.
    pub per_minute: u32,
    /// Currencies with the largest amount of each.
    pub amounts: Vec<(String, u64)>,
    /// Longest time of one attempt, in milliseconds.
    pub timeout_ms: u64,
    /// From when "not known" proves something, in milliseconds.
    pub not_found_after_ms: u64,
    /// How long the external system keeps a request, in milliseconds.
    pub kept_for_ms: u64,
    /// Usual duration, in milliseconds.
    pub expected_ms: u64,
}

impl OperationSpec {
    fn json(&self) -> Value {
        let amounts: serde_json::Map<String, Value> = self
            .amounts
            .iter()
            .map(|(currency, largest)| (currency.clone(), json!(largest)))
            .collect();
        json!({
            "name": self.name, "kind": self.kind.word(), "main": self.main,
            "enquiry": self.enquiry, "consent": self.consent, "purposes": self.purposes,
            "per_minute": self.per_minute, "amounts": amounts, "timeout_ms": self.timeout_ms,
            "not_found_after_ms": self.not_found_after_ms, "kept_for_ms": self.kept_for_ms,
            "expected_ms": self.expected_ms,
        })
    }
}

/// What two people have signed for one connector, as the release of the configuration hands it
/// over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    /// ID of the connector.
    pub connector_id: String,
    /// Types of the contract.
    pub types: Vec<String>,
    /// The document in force.
    pub document_id: String,
    /// Its digest.
    pub digest: [u8; 32],
    /// Identity of the program.
    pub program: String,
    /// Identity of the gate.
    pub gate: String,
    /// Version that was tested.
    pub version: String,
    /// Build that was tested.
    pub build_id: [u8; 32],
    /// What is offered.
    pub operations: Vec<OperationSpec>,
    /// What the document narrows beside the operations.
    pub rules: crate::Rules,
}

/// What is known of the health after one check.
struct Verdict {
    state: State,
    reason: Option<Reason>,
    good: i32,
    bad: i32,
}

/// The rules of §3.2 for one health check. A paused connector stays as it is.
fn judged(old: State, good: i32, bad: i32, answer: Option<HealthWord>) -> Verdict {
    let closed = old == State::Closed;
    match answer {
        Some(HealthWord::Ok) => {
            let good = good.saturating_add(1);
            let state = if good >= 3 {
                State::Healthy
            } else {
                State::Degraded
            };
            // A healthy connector stays so; a closed one opens at the first good check.
            let state = if old == State::Healthy { old } else { state };
            Verdict {
                state,
                reason: None,
                good,
                bad: 0,
            }
        }
        Some(HealthWord::Limited) => Verdict {
            state: State::Degraded,
            reason: Some(Reason::Limited),
            good: 0,
            bad: 0,
        },
        other => {
            let bad = bad.saturating_add(1);
            let down = other.is_some() || bad >= 3 || closed;
            Verdict {
                state: if down { State::Closed } else { old },
                reason: down.then_some(Reason::Down),
                good: 0,
                bad,
            }
        }
    }
}

/// A new state of health with the event of the change, in one transaction.
pub(crate) struct Change<'a> {
    pub(crate) connector: &'a str,
    pub(crate) state: State,
    pub(crate) reason: Option<Reason>,
    pub(crate) counts: (i32, i32),
    pub(crate) by: &'a str,
    pub(crate) hold: bool,
}

pub(crate) async fn set_health(
    tx: &mut Tx<'_>,
    (old, subject): (State, RowId),
    change: Change<'_>,
    now: At,
) -> Result<(), Fault> {
    let Change {
        connector,
        state,
        reason,
        counts,
        by,
        hold,
    } = change;
    let word = reason.map(Reason::code);
    let params = (
        connector,
        state.code(),
        word,
        counts.0,
        counts.1,
        by,
        now,
        hold,
    );
    tx.run::<SetHealth>(params).await?;
    if old != state {
        let event = ConnectorEvent::HealthChanged(ConnectorHealthChanged {
            connector_id: kit_contract::Code::parse(connector).map_err(|_| Fault::Damaged)?,
            old_state: old,
            new_state: state,
            reason,
        });
        tell(tx, IdempotencyKey::of_row(subject), &event).await?;
    }
    Ok(())
}

pub(crate) async fn locked_health(
    tx: &mut Tx<'_>,
    connector: &str,
) -> Result<((State, RowId), i32, i32), Fault> {
    let row = tx.optional::<LockHealth>((connector,)).await?;
    let (state, _, good, bad, subject) = row.ok_or(Fault::Own(ConnectorError::ConnectorUnknown))?;
    let state = State::of(&state).ok_or(Fault::Damaged)?;
    Ok(((state, subject), good, bad))
}

/// A value of the contract from the JSON that the database wrote.
pub(crate) fn read_json<T: Wire>(text: &str) -> Result<T, Fault> {
    let value: Value = serde_json::from_str(text).map_err(|_| Fault::Damaged)?;
    T::accept(value).map_err(|_| Fault::Damaged)
}

impl ConnectorModule {
    /// Takes over a registration that the release of the configuration has put in force, with
    /// its use. A connector begins `prepared` and `closed`.
    ///
    /// # Errors
    /// `WLT-1613` for a change of use that §3.1 does not draw, and an unavailable database.
    pub async fn register(
        &self,
        ctx: &mut Context,
        registration: &Registration,
        r#use: ConnectorUse,
    ) -> Result<(), kit_contract::Refusal<ConnectorError>> {
        let operations: Vec<Value> = registration
            .operations
            .iter()
            .map(OperationSpec::json)
            .collect();
        let operations = Value::from(operations).to_string();
        let rules = registration.rules.json().to_string();
        // Kept from the first registration on; this value is then not used.
        let path = self.random_path();
        let now = self.now();
        let done = ctx.transaction_boxed(Cause::operation("connector.Register"), |tx| {
            let operations = operations.clone();
            let rules = rules.clone();
            let path = path.clone();
            Box::pin(async move {
                let r = registration;
                let id = r.connector_id.as_str();
                tx.run::<PutRegistration>((
                    id,
                    &r.types,
                    &r.document_id,
                    &r.digest[..],
                    &r.program,
                    &r.gate,
                    &r.version,
                    &r.build_id[..],
                    &rules,
                    &path,
                ))
                .await?;
                tx.run::<DropOperations>((id,)).await?;
                tx.run::<PutOperations>((id, &operations)).await?;
                tx.run::<AddHealth>((id, now)).await?;
                tx.run::<SetUse>((id, r#use.code())).await?;
                Ok::<_, Fault>(())
            })
        });
        done.await.map_err(|fault| match fault {
            Fault::Database(_) => ConnectorError::IllegalState.into(),
            other => crate::fault::refusal(other),
        })
    }

    /// The random part of a callback address (§2.1).
    fn random_path(&self) -> String {
        const SIGNS: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
        let mut bytes = [0_u8; 26];
        self.0.random.fill(&mut bytes);
        bytes
            .iter()
            .filter_map(|b| SIGNS.get(usize::from(b & 31)))
            .map(|b| char::from(*b))
            .collect()
    }

    /// Compares what program and gate say with the registration and judges the health
    /// (`CNX-002`, `CNX-004`). It runs before `Configure` and at every health check.
    ///
    /// # Errors
    /// `WLT-1620` if a certificate does not name the registered identity, and an unavailable
    /// database.
    pub async fn check(
        &self,
        ctx: &mut Context,
        connector: &str,
    ) -> Result<(), kit_contract::Refusal<ConnectorError>> {
        self.checked(ctx, connector)
            .await
            .map_err(crate::fault::refusal)
    }

    async fn checked(&self, ctx: &mut Context, connector: &str) -> Result<(), Fault> {
        let found = ctx.read_boxed(|rx| {
            Box::pin(
                async move { Ok::<_, Fault>(rx.optional::<FindRegistration>((connector,)).await?) },
            )
        });
        let row = found.await?.ok_or(ConnectorError::ConnectorUnknown)?;
        // After a refused credential a test only every 5 min, so that no account is locked
        // (`CNX-073`).
        let since = At(self.now().0).earlier(core::time::Duration::from_secs(300));
        let waits = ctx.read_boxed(|rx| {
            Box::pin(async move {
                Ok::<_, Fault>(rx.optional::<CredentialWait>((connector, since)).await?)
            })
        });
        if waits.await?.is_some() {
            return Ok(());
        }
        let program = self.ports().program(connector);
        let identity = program.as_ref().map(|p| p.identity());
        // No certificate, no conversation: nothing is asked of an unproven program.
        let proven = identity.as_deref() == Some(row.0.as_str());
        let answer = match &program {
            Some(program) if proven => {
                let waited = tokio::time::timeout(CHECK_TIME, program.health()).await;
                waited.ok().flatten()
            }
            _ => None,
        };
        let finding = finding(&row, proven, answer.as_ref());
        self.apply_check(ctx, connector, finding, answer.map(|a| a.state))
            .await?;
        match finding {
            Some(Alarm::SenderNotProven) => Err(ConnectorError::SenderNotProven.into()),
            _ => Ok(()),
        }
    }

    async fn apply_check(
        &self,
        ctx: &mut Context,
        connector: &str,
        finding: Option<Alarm>,
        word: Option<HealthWord>,
    ) -> Result<(), Fault> {
        let now = self.now();
        let minute = self.0.clock.now().unix_millis().rem_euclid(86_400_000) / 60_000;
        let done = ctx.transaction_boxed(Cause::operation("connector.Check"), |tx| {
            Box::pin(async move {
                let (found, good, bad) = locked_health(tx, connector).await?;
                let old = found.0;
                if old == State::Paused {
                    return Ok(());
                }
                let blocked = tx.optional::<MainBlocked>((connector,)).await?.is_some();
                let verdict = match finding {
                    Some(alarm) => Verdict {
                        state: State::Closed,
                        reason: Some(if alarm == Alarm::SenderNotProven {
                            Reason::Gate
                        } else {
                            Reason::ManifestDiffers
                        }),
                        good: 0,
                        bad: 0,
                    },
                    // A main operation whose breaker is open keeps the connector closed.
                    None if blocked => Verdict {
                        state: State::Closed,
                        reason: Some(Reason::Breaker),
                        good: 0,
                        bad: 0,
                    },
                    None => judged(old, good, bad, word),
                };
                let verdict = narrowed(tx, connector, verdict, minute).await?;
                let change = Change {
                    connector,
                    state: verdict.state,
                    reason: verdict.reason,
                    counts: (verdict.good, verdict.bad),
                    by: "system",
                    hold: false,
                };
                set_health(tx, found, change, now).await
            })
        });
        done.await?;
        if let Some(alarm) = finding {
            self.ports().alarm(connector, alarm);
        }
        Ok(())
    }

    pub(crate) async fn status(
        &self,
        ctx: &mut Context,
        connector: &str,
    ) -> Result<ConnectorStatus, Fault> {
        let text = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.optional::<FindStatus>((connector,)).await?) })
        });
        let text = text.await?.and_then(|row| row.0);
        read_json(&text.ok_or(ConnectorError::ConnectorUnknown)?)
    }

    pub(crate) async fn routes(
        &self,
        ctx: &mut Context,
        kind: &str,
    ) -> Result<Vec<ConnectorRoute>, Fault> {
        let rows = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.all::<ListRoutesQuery>((kind,)).await?) })
        });
        rows.await?.iter().map(|row| read_json(&row.0)).collect()
    }
}

/// What the hours of the document and a slow system take from a good check (§3.2).
async fn narrowed(
    tx: &mut Tx<'_>,
    connector: &str,
    verdict: Verdict,
    minute: i64,
) -> Result<Verdict, Fault> {
    if !matches!(verdict.state, State::Healthy | State::Degraded) {
        return Ok(verdict);
    }
    let hours = tx.optional::<Hours>((connector,)).await?.and_then(|r| r.0);
    if !crate::rules::within(hours.as_deref().ok_or(Fault::Damaged)?, minute)? {
        return Ok(Verdict {
            state: State::Closed,
            reason: Some(Reason::Hours),
            ..verdict
        });
    }
    if verdict.state == State::Healthy && tx.optional::<Slow>((connector,)).await?.is_some() {
        // A closed connector opens as degraded at once; a healthy one steps down.
        return Ok(Verdict {
            state: State::Degraded,
            reason: Some(Reason::Slow),
            ..verdict
        });
    }
    Ok(verdict)
}

type Row = (
    String,
    String,
    String,
    Vec<u8>,
    Vec<u8>,
    Vec<String>,
    Vec<String>,
);

/// What differs between the registration and the conversation.
fn finding(row: &Row, proven: bool, answer: Option<&HealthAnswer>) -> Option<Alarm> {
    let (_, gate, version, build, digest, types, operations) = row;
    if !proven {
        return Some(Alarm::SenderNotProven);
    }
    let said: &Description = &answer?.said;
    if said.gate != *gate {
        return Some(Alarm::SenderNotProven);
    }
    let sorted = |list: &[String]| {
        let mut list = list.to_vec();
        list.sort();
        list
    };
    let same = said.version == *version
        && said.build_id[..] == build[..]
        && said.digest[..] == digest[..]
        && sorted(&said.types) == sorted(types)
        && sorted(&said.operations) == sorted(operations);
    (!same).then_some(Alarm::ManifestDiffers)
}
