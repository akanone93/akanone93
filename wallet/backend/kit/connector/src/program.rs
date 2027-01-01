// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The run of a request and of an enquiry (§4, §6). One attempt, never a repeat by itself.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};

use aws_lc_rs::digest::{SHA256, digest};
use proofs::{Hash, SeenResult, Word};
use serde_json::{Map, Value};

use crate::{
    ANSWER_BYTES, Call, Class, Detail, Enquiry, Envelope, Finding, Gate, Intended, Manifest,
    Message, Operation, OperationDecl, Outcome, RawAnswer, ReadContext, Reading, Record, Seen,
    Sent, Signing, Trust, WriteContext, findings, strict,
};

/// The longest code of an external system that is taken.
const CODE: usize = 35;
/// The most that the program keeps of the time left for its own work.
const OWN_MS: u64 = 300;

/// A connector program: what it is and what it remembers while it runs. Nothing it holds is
/// needed after a restart (§6.9); without its memory an answer of an enquiry about money has no
/// statement and counts as unknown. Many requests run at a time; no lock is held while the
/// external system answers.
pub struct Program {
    pub(crate) manifest: Manifest,
    pub(crate) connector_id: String,
    pub(crate) trust: Trust,
    configs: Mutex<Vec<String>>,
    /// Permits under which something was written or is being written, until they expire.
    used: Mutex<BTreeMap<[u8; 32], u64>>,
    issued: Mutex<Issued>,
    pub(crate) signing: Option<Signing>,
}

/// Instruction and permit of the latest requests with money, by request key.
#[derive(Default)]
struct Issued {
    of: BTreeMap<String, (Hash, Hash)>,
    order: VecDeque<String>,
}

/// The most requests with money that are remembered for an enquiry.
const REMEMBERED: usize = 100_000;

impl Issued {
    fn keep(&mut self, key: &str, both: (Hash, Hash)) {
        if self.of.insert(key.to_owned(), both).is_none() {
            self.order.push_back(key.to_owned());
        }
        if self.order.len() > REMEMBERED
            && let Some(oldest) = self.order.pop_front()
        {
            self.of.remove(&oldest);
        }
    }
}

/// What is held stays whole when a thread ended with a fault: each change is one step.
fn held<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An earlier request that is asked about.
#[derive(Debug, Clone, Copy)]
pub struct Earlier {
    /// When it was sent first, in milliseconds.
    pub first_sent_ms: u64,
    /// When it was sent last.
    pub last_sent_ms: u64,
    /// The instant after which the gate lets nothing out, only with money.
    pub not_after_ms: Option<u64>,
    /// Whether the external system had accepted it.
    pub was_accepted: bool,
}

fn hashed(bytes: &[u8]) -> [u8; 32] {
    let mut out = [0; 32];
    out.copy_from_slice(digest(&SHA256, bytes).as_ref());
    out
}

fn record(message: &Message, answer: Option<&[u8]>) -> Record {
    let masked: Map<String, Value> = message
        .body
        .iter()
        .map(|(name, value)| {
            let shown = message.open.contains(&name.as_str());
            let value = if shown { value.clone() } else { "....".into() };
            (name.clone(), value)
        })
        .collect();
    Record {
        request_hash: hashed(&message.bytes()),
        answer_hash: answer.map(hashed),
        masked: Value::Object(masked).to_string(),
    }
}

/// Whether the answer names something else than was asked. Money in an answer to a request that
/// this program no longer holds cannot be compared.
fn differs(seen: &Seen, request: Option<&impl Intended>, reference: &str) -> bool {
    let other = |named: &Option<String>, asked: &str| named.as_ref().is_some_and(|n| n != asked);
    let money = match request.map(Intended::intended) {
        Some(Some((amount, currency, to))) => {
            seen.amount.is_some_and(|a| a != amount)
                || other(&seen.currency, currency)
                || other(&seen.destination, to)
        }
        Some(None) => false,
        None => seen.amount.is_some() || seen.currency.is_some() || seen.destination.is_some(),
    };
    money || other(&seen.reference, reference)
}

/// A success is one only with a reference and about exactly this request.
fn certain<A>(answer: A, external_ref: String, other: bool) -> Outcome<A> {
    let unknown = |detail| Outcome::of(Class::Unknown, Some(detail), true);
    if external_ref.is_empty() || external_ref.len() > 64 {
        return unknown(Detail::AnswerUnreadable);
    }
    if other {
        return unknown(Detail::AnswerDiffers);
    }
    let mut done = Outcome::of(Class::Done, None, true);
    done.content = Some(answer);
    done.external_ref = Some(external_ref);
    done
}

/// The answer classes that the status of the protocol decides alone (§4.1).
fn by_status<A>(manifest: &Manifest, status: u16, value: bool) -> Option<Outcome<A>> {
    let out = |class, detail| Some(Outcome::of(class, Some(detail), true));
    match status {
        401 | 403 if value => out(Class::Busy, Detail::AuthenticationFailed),
        401 | 403 => out(Class::NotSent, Detail::AuthenticationFailed),
        429 => out(Class::Busy, Detail::ExternalBusy),
        500..=599 if manifest.server_error_means_not_executed => {
            out(Class::Busy, Detail::ServerError)
        }
        500..=599 => out(Class::Unknown, Detail::ServerError),
        _ => None,
    }
}

impl Program {
    /// A program for one connector of one cell.
    #[must_use]
    pub fn new(manifest: Manifest, connector_id: &str, trust: Trust) -> Self {
        Self {
            manifest,
            connector_id: connector_id.to_owned(),
            trust,
            configs: Mutex::default(),
            used: Mutex::default(),
            issued: Mutex::default(),
            signing: None,
        }
    }

    /// The program signs its statements with this key.
    #[must_use]
    pub fn signing(mut self, signing: Signing) -> Self {
        self.signing = Some(signing);
        self
    }

    /// What the program offers.
    #[must_use]
    pub const fn describe(&self) -> &Manifest {
        &self.manifest
    }

    /// `Configure`: a document without a fault is taken, and the two latest versions are held.
    /// With a fault the former one stays in use.
    pub fn configure(&self, version: &str, document: &Map<String, Value>) -> Vec<Finding> {
        let found = findings(self.manifest.settings, document);
        if found.is_empty() {
            let mut configs = held(&self.configs);
            configs.retain(|v| v != version);
            configs.push(version.to_owned());
            if configs.len() > 2 {
                configs.remove(0);
            }
        }
        found
    }

    /// The version of the configuration in use.
    #[must_use]
    pub fn configured(&self) -> Option<String> {
        held(&self.configs).last().cloned()
    }

    fn admitted(&self, envelope: &Envelope, now_ms: u64) -> Result<(), Detail> {
        let other = envelope.cell != self.trust.cell.write()
            || envelope.env != self.trust.env
            || envelope.connector_id != self.connector_id;
        // A simulator takes nothing that is live, whatever the configuration says.
        if other || self.manifest.simulator && envelope.env == proofs::Env::Live {
            return Err(Detail::WrongConnector);
        }
        if !held(&self.configs).contains(&envelope.config_version) {
            return Err(Detail::ConfigUnknown);
        }
        if envelope.deadline_ms <= now_ms {
            return Err(Detail::Expired);
        }
        Ok(())
    }

    /// Money leaves only with a permit for exactly this request, once. The permit counts as used
    /// from here on, so that of two requests at a time only one goes on.
    fn permitted<R: Intended>(
        &self,
        declared: &OperationDecl,
        envelope: &Envelope,
        request: &R,
        statements: Option<(&str, &str)>,
        now_ms: u64,
    ) -> Result<Option<[u8; 32]>, Detail> {
        if !declared.value {
            return match statements {
                None => Ok(None),
                Some(_) => Err(Detail::PermitInvalid),
            };
        }
        let order = statements
            .zip(request.intended())
            .and_then(|(both, money)| {
                let key = &*envelope.request_key;
                let call = (&*envelope.connector_id, declared.name, key);
                self.trust.order(call, money, both, now_ms)
            });
        let order = order.ok_or(Detail::PermitInvalid)?;
        let mut used = held(&self.used);
        // An expired permit is refused by its time and need not be remembered.
        used.retain(|_, until| *until > now_ms);
        if order.not_after_ms <= now_ms
            || used.insert(order.permit_hash, order.not_after_ms).is_some()
        {
            return Err(Detail::PermitInvalid);
        }
        Ok(Some(order.permit_hash))
    }

    /// Makes one attempt.
    pub fn execute<O: Operation>(
        &self,
        envelope: &Envelope,
        request: &O::Request,
        statements: Option<(&str, &str)>,
        now_ms: u64,
        gate: &mut dyn Gate,
    ) -> Outcome<O::Answer> {
        let refused = |detail| Outcome::of(Class::NotSent, Some(detail), false);
        let checked = self.admitted(envelope, now_ms).and_then(|()| {
            let declared = self.manifest.operation(O::NAME);
            let declared = declared.ok_or(Detail::RequestInvalid)?;
            let permit = self.permitted(declared, envelope, request, statements, now_ms)?;
            Ok((declared, permit))
        });
        let (declared, permit_hash) = match checked {
            Ok(checked) => checked,
            Err(detail) => return refused(detail),
        };
        let cx = WriteContext {
            reference: envelope.request_key.clone(),
            now_ms,
        };
        let Ok(message) = O::write(request, &cx) else {
            self.unused(permit_hash);
            return refused(Detail::RequestInvalid);
        };
        let left = envelope.deadline_ms.saturating_sub(now_ms);
        let call = Call {
            operation: O::NAME,
            request_key: &envelope.request_key,
            statements,
            now_ms,
            deadline_ms: envelope.deadline_ms.saturating_sub((left / 10).min(OWN_MS)),
        };
        let sent = gate.exchange(&call, &message);
        if matches!(sent, Sent::NotWritten(_)) {
            self.unused(permit_hash);
        } else if let (Some(_), Some(both)) = (permit_hash, statements) {
            let both = (Hash::of(both.0.as_bytes()), Hash::of(both.1.as_bytes()));
            held(&self.issued).keep(&envelope.request_key, both);
        }
        let request = Some(request);
        let mut outcome = self.judged::<O>(declared, &sent, request, &cx.reference, now_ms);
        // "Duplicate" is never a refusal: the program asks for the first result, and the
        // statement then names the message that holds it.
        let mut said = None;
        if let Some(Reading::Duplicate) = read::<O>(&sent, request, &cx.reference) {
            let asked = Self::ask::<O>(envelope, declared, now_ms, gate);
            outcome = self.judged::<O>(declared, &asked, request, &cx.reference, now_ms);
            outcome.written = true;
            said = Some(asked);
        }
        let answer = match said.as_ref().unwrap_or(&sent) {
            Sent::Answered { body, .. } if body.len() <= ANSWER_BYTES => Some(body.as_slice()),
            _ => None,
        };
        outcome.record = outcome.written.then(|| record(&message, answer));
        self.state(declared, envelope, &mut outcome, now_ms);
        outcome
    }

    /// Nothing left under this permit, so it still serves.
    fn unused(&self, permit: Option<[u8; 32]>) {
        if let Some(permit) = permit {
            held(&self.used).remove(&permit);
        }
    }

    fn ask<O: Operation>(
        envelope: &Envelope,
        declared: &OperationDecl,
        now_ms: u64,
        gate: &mut dyn Gate,
    ) -> Sent {
        let cx = WriteContext {
            reference: envelope.request_key.clone(),
            now_ms,
        };
        let operation = match declared.enquiry {
            Enquiry::Reversal => "Undo",
            _ => "GetOutcome",
        };
        let call = Call {
            operation,
            request_key: &envelope.request_key,
            statements: None,
            now_ms,
            deadline_ms: envelope.deadline_ms,
        };
        gate.exchange(&call, &O::enquiry(&cx))
    }

    /// Signs what became of a request with money.
    fn state<A>(
        &self,
        declared: &OperationDecl,
        envelope: &Envelope,
        outcome: &mut Outcome<A>,
        now_ms: u64,
    ) {
        let result = match (outcome.class, outcome.detail) {
            (Class::Done, _) => SeenResult::Executed,
            (Class::Refused | Class::Busy, _) | (Class::NotSent, Some(Detail::NotKnown)) => {
                SeenResult::NotExecuted
            }
            (Class::Accepted | Class::Unknown, _) => SeenResult::Unknown,
            (Class::NotSent, _) => return,
        };
        let seen = held(&self.issued).of.get(&envelope.request_key).copied();
        let answer = outcome.record.as_ref().and_then(|r| r.answer_hash);
        if let (true, Some(both), Some(signing)) = (declared.value, seen, &self.signing) {
            // Without a message of the external system there is nothing to state.
            let Some(raw_hash) = answer else { return };
            let reference = outcome.external_ref.as_deref();
            let names = (
                &*self.connector_id,
                reference.unwrap_or(&envelope.request_key),
            );
            outcome.statement = signing.outcome(&self.trust, names, raw_hash, both, result, now_ms);
        }
    }

    fn judged<O: Operation>(
        &self,
        declared: &OperationDecl,
        sent: &Sent,
        request: Option<&O::Request>,
        reference: &str,
        now_ms: u64,
    ) -> Outcome<O::Answer> {
        let unknown = |detail| Outcome::of(Class::Unknown, Some(detail), true);
        match sent {
            Sent::NotWritten(detail) => {
                return Outcome::of(Class::NotSent, Some(*detail), false);
            }
            Sent::Lost => return unknown(Detail::ConnectionLost),
            Sent::TimedOut => return unknown(Detail::Timeout),
            Sent::Answered { status, .. } => {
                if let Some(out) = by_status(&self.manifest, *status, declared.value) {
                    return out;
                }
            }
        }
        let Some(reading) = read::<O>(sent, request, reference) else {
            return unknown(Detail::AnswerUnreadable);
        };
        match reading {
            Reading::Done {
                answer,
                external_ref,
                seen,
            } => {
                let other = differs(&seen, request, reference);
                certain(answer, external_ref, other)
            }
            Reading::Refused { code } => self.coded(code),
            Reading::Accepted { external_ref } => {
                let mut accepted = Outcome::of(Class::Accepted, None, true);
                accepted.external_ref = external_ref;
                accepted
            }
            Reading::Busy { retry_after_ms } => {
                let mut busy = Outcome::of(Class::Busy, Some(Detail::ExternalBusy), true);
                busy.retry_after_ms = Some(retry_after_ms.max(now_ms));
                busy
            }
            Reading::Reversed { code } if declared.enquiry == Enquiry::Reversal => {
                let mut refused = Outcome::of(Class::Refused, None, true);
                refused.external_code = Some(code);
                refused
            }
            // Only an enquiry may be told that the request is not known.
            Reading::Absent | Reading::Duplicate | Reading::Reversed { .. } | Reading::Unknown => {
                unknown(Detail::AnswerUnreadable)
            }
        }
    }

    /// A code is final only if the table says so; one that nobody explained stays open.
    fn coded<A>(&self, code: String) -> Outcome<A> {
        let plain =
            code.len() <= CODE && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        if !plain || code.is_empty() {
            return Outcome::of(Class::Unknown, Some(Detail::AnswerUnreadable), true);
        }
        let reason = self.manifest.refusals.iter().find(|(c, _)| *c == code);
        let mut out = if let Some((_, reason)) = reason {
            let mut refused = Outcome::of(Class::Refused, None, true);
            refused.reason = Some(*reason);
            refused
        } else if self.manifest.busy.contains(&code.as_str()) {
            Outcome::of(Class::Busy, Some(Detail::ExternalBusy), true)
        } else {
            Outcome::of(Class::Unknown, Some(Detail::CodeUnknown), true)
        };
        out.external_code = Some(code);
        out
    }

    /// Asks about an earlier request and never executes it (§6). The request itself is given
    /// where it is still known: an enquiry names only its key. "Not known" is proof only
    /// late enough, while the external system still keeps results, and for a request that it
    /// had not accepted.
    pub fn enquire<O: Operation>(
        &self,
        envelope: &Envelope,
        request: Option<&O::Request>,
        earlier: Earlier,
        now_ms: u64,
        gate: &mut dyn Gate,
    ) -> Outcome<O::Answer> {
        if let Err(detail) = self.admitted(envelope, now_ms) {
            return Outcome::of(Class::Unknown, Some(detail), false);
        }
        let Some(declared) = self.manifest.operation(O::NAME) else {
            return Outcome::of(Class::Unknown, Some(Detail::RequestInvalid), false);
        };
        if declared.enquiry == Enquiry::StatementOnly {
            return Outcome::of(Class::Unknown, Some(Detail::NotKnownYet), false);
        }
        let sent = Self::ask::<O>(envelope, declared, now_ms, gate);
        let reference = &envelope.request_key;
        let absent = matches!(read::<O>(&sent, request, reference), Some(Reading::Absent))
            && matches!(sent, Sent::Answered { status: 200, .. });
        let mut outcome = if absent {
            let since = earlier.last_sent_ms.max(earlier.not_after_ms.unwrap_or(0));
            let late = now_ms >= since.saturating_add(declared.not_found_after_ms);
            let kept = now_ms <= earlier.first_sent_ms.saturating_add(declared.kept_for_ms);
            if late && kept && !earlier.was_accepted {
                Outcome::of(Class::NotSent, Some(Detail::NotKnown), true)
            } else {
                Outcome::of(Class::Unknown, Some(Detail::NotKnownYet), true)
            }
        } else {
            let mut outcome = self.judged::<O>(declared, &sent, request, reference, now_ms);
            // Nothing that happens to a question proves that the request never left.
            if matches!(outcome.class, Class::NotSent | Class::Busy) {
                outcome = Outcome::of(Class::Unknown, outcome.detail, false);
            }
            outcome
        };
        if let Sent::Answered { body, .. } = &sent {
            outcome.record = Some(record(
                &O::enquiry(&WriteContext {
                    reference: reference.clone(),
                    now_ms,
                }),
                Some(body),
            ));
        }
        self.state(declared, envelope, &mut outcome, now_ms);
        outcome
    }
}

/// What the connector reads in an answer that is within the limits.
fn read<O: Operation>(
    sent: &Sent,
    request: Option<&O::Request>,
    reference: &str,
) -> Option<Reading<O::Answer>> {
    let Sent::Answered { body, status } = sent else {
        return None;
    };
    let answer = RawAnswer {
        status: *status,
        body: if O::JSON {
            strict(body, ANSWER_BYTES)?
        } else {
            (body.len() <= ANSWER_BYTES).then(Map::new)?
        },
        raw: body.clone(),
    };
    let cx = ReadContext {
        reference: reference.to_owned(),
    };
    Some(match request {
        Some(request) => O::read(request, &answer, &cx),
        None => O::read_outcome(&answer, &cx),
    })
}
