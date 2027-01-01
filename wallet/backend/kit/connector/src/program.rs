// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The run of a request and of an enquiry (§4, §6). One attempt, never a repeat by itself.

use std::collections::{BTreeMap, BTreeSet};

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
/// statement and counts as unknown.
pub struct Program {
    pub(crate) manifest: Manifest,
    pub(crate) connector_id: String,
    pub(crate) trust: Trust,
    pub(crate) configs: Vec<String>,
    /// Permits under which something was written.
    used: BTreeSet<[u8; 32]>,
    /// Instruction and permit of each request with money, by request key.
    issued: BTreeMap<String, (Hash, Hash)>,
    pub(crate) signing: Option<Signing>,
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

/// Whether the answer names something else than was asked.
fn differs(seen: &Seen, request: &impl Intended, reference: &str) -> bool {
    let other = |named: &Option<String>, asked: &str| named.as_ref().is_some_and(|n| n != asked);
    let money = request.intended().is_some_and(|(amount, currency, to)| {
        seen.amount.is_some_and(|a| a != amount)
            || other(&seen.currency, currency)
            || other(&seen.destination, to)
    });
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
            configs: Vec::new(),
            used: BTreeSet::new(),
            issued: BTreeMap::new(),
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
    pub fn configure(&mut self, version: &str, document: &Map<String, Value>) -> Vec<Finding> {
        let found = findings(self.manifest.settings, document);
        if found.is_empty() {
            self.configs.retain(|v| v != version);
            self.configs.push(version.to_owned());
            if self.configs.len() > 2 {
                self.configs.remove(0);
            }
        }
        found
    }

    fn admitted(&self, envelope: &Envelope, now_ms: u64) -> Result<(), Detail> {
        let other = envelope.cell != self.trust.cell.write()
            || envelope.env != self.trust.env
            || envelope.connector_id != self.connector_id;
        // A simulator takes nothing that is live, whatever the configuration says.
        if other || self.manifest.simulator && envelope.env == proofs::Env::Live {
            return Err(Detail::WrongConnector);
        }
        if !self.configs.contains(&envelope.config_version) {
            return Err(Detail::ConfigUnknown);
        }
        if envelope.deadline_ms <= now_ms {
            return Err(Detail::Expired);
        }
        Ok(())
    }

    /// Money leaves only with a permit for exactly this request, once.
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
        if order.not_after_ms <= now_ms || self.used.contains(&order.permit_hash) {
            return Err(Detail::PermitInvalid);
        }
        Ok(Some(order.permit_hash))
    }

    /// Makes one attempt.
    pub fn execute<O: Operation>(
        &mut self,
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
        if let (Some(hash), Some(both), false) =
            (permit_hash, statements, matches!(sent, Sent::NotWritten(_)))
        {
            self.used.insert(hash);
            let both = (Hash::of(both.0.as_bytes()), Hash::of(both.1.as_bytes()));
            self.issued.insert(envelope.request_key.clone(), both);
        }
        let mut outcome = self.judged::<O>(declared, &sent, request, &cx.reference, now_ms);
        // "Duplicate" is never a refusal: the program asks for the first result, and the
        // statement then names the message that holds it.
        let mut said = None;
        if let Some(Reading::Duplicate) = read::<O>(&sent, request, &cx.reference) {
            let asked = Self::ask::<O>(envelope, request, declared, now_ms, gate);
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

    fn ask<O: Operation>(
        envelope: &Envelope,
        _: &O::Request,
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
        let seen = self.issued.get(&envelope.request_key);
        let answer = outcome.record.as_ref().and_then(|r| r.answer_hash);
        if let (true, Some(both), Some(signing)) = (declared.value, seen, &self.signing) {
            // Without a message of the external system there is nothing to state.
            let Some(raw_hash) = answer else { return };
            let reference = outcome.external_ref.as_deref();
            let names = (
                &*self.connector_id,
                reference.unwrap_or(&envelope.request_key),
            );
            outcome.statement =
                signing.outcome(&self.trust, names, raw_hash, *both, result, now_ms);
        }
    }

    fn judged<O: Operation>(
        &self,
        declared: &OperationDecl,
        sent: &Sent,
        request: &O::Request,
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

    /// Asks about an earlier request and never executes it (§6). "Not known" is proof only
    /// late enough, while the external system still keeps results, and for a request that it
    /// had not accepted.
    pub fn enquire<O: Operation>(
        &mut self,
        envelope: &Envelope,
        request: &O::Request,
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
        let sent = Self::ask::<O>(envelope, request, declared, now_ms, gate);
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
    request: &O::Request,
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
    Some(O::read(request, &answer, &cx))
}
