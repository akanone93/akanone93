// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The run of a request and of an enquiry (§4, §6). One attempt, never a repeat by itself.

use std::collections::BTreeSet;

use proofs::Word;

use aws_lc_rs::digest::{SHA256, digest};
use serde_json::{Map, Value};

use crate::{
    ANSWER_BYTES, Class, DEPTH, Detail, Envelope, Gate, Intended, Manifest, Message, Operation,
    OperationDecl, Outcome, RawAnswer, ReadContext, Reading, Record, Seen, Sent, Trust,
    WriteContext, shallow,
};

/// The longest code of an external system that is taken.
const CODE: usize = 35;

/// A connector program: what it is and what it remembers while it runs. Nothing it holds is
/// needed after a restart (§6.9).
pub struct Program {
    manifest: Manifest,
    connector_id: String,
    trust: Trust,
    configs: Vec<String>,
    /// Permits under which something was written.
    used: BTreeSet<[u8; 32]>,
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

fn bytes_of(body: &Map<String, Value>) -> Vec<u8> {
    Value::Object(body.clone()).to_string().into_bytes()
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
        request_hash: hashed(&bytes_of(&message.body)),
        answer_hash: answer.map(hashed),
        masked: Value::Object(masked).to_string(),
    }
}

/// An answer within the limits; size and depth are checked before anything else.
fn readable(bytes: &[u8]) -> Option<RawAnswer> {
    if bytes.len() > ANSWER_BYTES {
        return None;
    }
    let value: Value = serde_json::from_slice(bytes).ok()?;
    match value {
        Value::Object(ref fields) if shallow(&value, DEPTH) => Some(RawAnswer {
            body: fields.clone(),
        }),
        _ => None,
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
        }
    }

    /// What the program offers.
    #[must_use]
    pub const fn describe(&self) -> &Manifest {
        &self.manifest
    }

    /// Takes a configuration version; the two latest are held.
    pub fn configure(&mut self, version: &str) {
        self.configs.retain(|v| v != version);
        self.configs.push(version.to_owned());
        if self.configs.len() > 2 {
            self.configs.remove(0);
        }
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
        gate: &mut impl Gate,
    ) -> Outcome<O::Answer> {
        let refused = |detail| Outcome::of(Class::NotSent, Some(detail), false);
        let checked = self.admitted(envelope, now_ms).and_then(|()| {
            let declared = self.manifest.operation(O::NAME);
            let declared = declared.ok_or(Detail::RequestInvalid)?;
            self.permitted(declared, envelope, request, statements, now_ms)
        });
        let permit_hash = match checked {
            Ok(hash) => hash,
            Err(detail) => return refused(detail),
        };
        let cx = WriteContext {
            reference: envelope.request_key.clone(),
        };
        let Ok(message) = O::write(request, &cx) else {
            return refused(Detail::RequestInvalid);
        };
        let sent = gate.exchange(O::NAME, &message, statements.map(|s| s.1));
        if let (Some(hash), false) = (permit_hash, matches!(sent, Sent::NotWritten)) {
            self.used.insert(hash);
        }
        let mut outcome = self.judged::<O>(&sent, request, &cx.reference, now_ms);
        let answer = match &sent {
            Sent::Answered(bytes) if bytes.len() <= ANSWER_BYTES => Some(bytes.as_slice()),
            _ => None,
        };
        outcome.record = outcome.written.then(|| record(&message, answer));
        outcome
    }

    fn judged<O: Operation>(
        &self,
        sent: &Sent,
        request: &O::Request,
        reference: &str,
        now_ms: u64,
    ) -> Outcome<O::Answer> {
        let unknown = |detail| Outcome::of(Class::Unknown, Some(detail), true);
        let bytes = match sent {
            Sent::NotWritten => {
                return Outcome::of(Class::NotSent, Some(Detail::ConnectFailed), false);
            }
            Sent::Lost => return unknown(Detail::ConnectionLost),
            Sent::TimedOut => return unknown(Detail::Timeout),
            Sent::Answered(bytes) => bytes,
        };
        let Some(answer) = readable(bytes) else {
            return unknown(Detail::AnswerUnreadable);
        };
        let cx = ReadContext {
            reference: reference.to_owned(),
        };
        match O::read(request, &answer, &cx) {
            Reading::Done {
                answer,
                external_ref,
                seen,
            } => {
                if external_ref.is_empty() || external_ref.len() > 64 {
                    return unknown(Detail::AnswerUnreadable);
                }
                if differs(&seen, request, reference) {
                    return unknown(Detail::AnswerDiffers);
                }
                let mut done = Outcome::of(Class::Done, None, true);
                done.content = Some(answer);
                done.external_ref = Some(external_ref);
                done
            }
            Reading::Refused { code } => self.coded(code),
            Reading::Accepted { external_ref } => {
                let mut accepted = Outcome::of(Class::Accepted, None, true);
                accepted.external_ref = external_ref;
                accepted
            }
            Reading::Busy { retry_after_ms } => {
                let mut busy = Outcome::of(Class::Busy, None, true);
                busy.retry_after_ms = Some(retry_after_ms.max(now_ms));
                busy
            }
            // Only an enquiry may be told that the request is not known.
            Reading::Absent | Reading::Unknown => unknown(Detail::AnswerUnreadable),
        }
    }

    /// A code is final only if the table says so; one that nobody explained stays open.
    fn coded<A>(&self, code: String) -> Outcome<A> {
        let plain = code.len() <= CODE && code.bytes().all(|b| b.is_ascii_alphanumeric());
        if !plain || code.is_empty() {
            return Outcome::of(Class::Unknown, Some(Detail::AnswerUnreadable), true);
        }
        let reason = self.manifest.refusals.iter().find(|(c, _)| *c == code);
        let mut out = if let Some((_, reason)) = reason {
            let mut refused = Outcome::of(Class::Refused, None, true);
            refused.reason = Some(*reason);
            refused
        } else if self.manifest.busy.contains(&code.as_str()) {
            Outcome::of(Class::Busy, None, true)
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
        gate: &mut impl Gate,
    ) -> Outcome<O::Answer> {
        if let Err(detail) = self.admitted(envelope, now_ms) {
            return Outcome::of(Class::Unknown, Some(detail), false);
        }
        let Some(declared) = self.manifest.operation(O::NAME) else {
            return Outcome::of(Class::Unknown, Some(Detail::RequestInvalid), false);
        };
        let cx = WriteContext {
            reference: envelope.request_key.clone(),
        };
        let message = O::enquiry(&cx);
        let sent = gate.exchange("GetOutcome", &message, None);
        let absent = match &sent {
            Sent::Answered(bytes) => readable(bytes).is_some_and(|answer| {
                let cx = ReadContext {
                    reference: cx.reference.clone(),
                };
                matches!(O::read(request, &answer, &cx), Reading::Absent)
            }),
            _ => false,
        };
        if !absent {
            let mut outcome = self.judged::<O>(&sent, request, &cx.reference, now_ms);
            // Nothing that happens to a question proves that the request never left.
            if outcome.class == Class::NotSent {
                outcome = Outcome::of(Class::Unknown, outcome.detail, false);
            }
            return outcome;
        }
        let since = earlier.last_sent_ms.max(earlier.not_after_ms.unwrap_or(0));
        let late = now_ms >= since.saturating_add(declared.not_found_after_ms);
        let kept = now_ms <= earlier.first_sent_ms.saturating_add(declared.kept_for_ms);
        if late && kept && !earlier.was_accepted {
            Outcome::of(Class::NotSent, Some(Detail::NotKnown), true)
        } else {
            Outcome::of(Class::Unknown, Some(Detail::NotKnownYet), true)
        }
    }
}
