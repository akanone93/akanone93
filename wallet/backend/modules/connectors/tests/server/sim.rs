// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A connector program with its gate and the external system behind it, in one. Like program
//! and gate it refuses money without a fitting instruction and an unused permit.

use core::future::pending;
use core::time::Duration;
use std::sync::Mutex;

use connectors::{
    ConnectorAnswerClass as Class, ConnectorDetail as Detail, ConnectorInboundAnswer, Exchange,
    FileRead, HealthAnswer, HttpAnswer, Inquiry, Later, ListedFile, Program, Raw, Reading, Reply,
    Wanted,
};
use connectors::{
    ConnectorCredentialAction, ConnectorCredentialState, CredentialReport, GateAnswer, NewTarget,
};
use kit_ids::Instant;
use proofs::SeenResult;

use crate::signer::outcome;
use crate::world::{identity, trust};

/// How the next requests are answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Honest,
    /// The request is executed and the answer is lost or cut off.
    Lost,
    /// No answer ever comes.
    Silent,
    /// The answer comes after this many milliseconds.
    Slow(u64),
    /// An answer of megabytes.
    Huge,
    NotSent,
    Busy,
    /// Success with the statement of another instruction.
    OtherInstruction,
    /// Success with another reference than the statement names.
    OtherReference,
    NoStatement,
}

pub(crate) fn reply(class: Class, detail: Option<Detail>) -> Reply {
    Reply {
        class,
        detail,
        repeat_useful: true,
        retry_after: None,
        expected_by: None,
        external_ref: None,
        external_code: None,
        statement: None,
        content: Vec::new(),
        record: None,
    }
}

pub(crate) struct Sim {
    pub(crate) identity: Mutex<String>,
    pub(crate) health: Mutex<Option<HealthAnswer>>,
    pub(crate) mode: Mutex<Mode>,
    /// Every request that arrived.
    pub(crate) received: Mutex<Vec<Exchange>>,
    /// Keys of the payments that the external system has made.
    pub(crate) executed: Mutex<Vec<String>>,
    used: Mutex<Vec<String>>,
    pub(crate) enquiries: Mutex<Vec<Inquiry>>,
    pub(crate) enquiry_answer: Mutex<Option<Reply>>,
    /// What the program makes of each sealed message.
    pub(crate) messages: Mutex<Vec<(String, Reading)>>,
    /// The answers it was asked to write.
    pub(crate) written: Mutex<Vec<ConnectorInboundAnswer>>,
    /// What the external system offers: the name, the size it states and what reading gives.
    pub(crate) files: Mutex<Vec<(ListedFile, Option<FileRead>)>>,
    /// Payment files that arrived, with their lines.
    pub(crate) sent_files: Mutex<Vec<(String, Vec<Exchange>)>>,
    /// An answer that every request gets instead of the one of the mode.
    pub(crate) answer: Mutex<Option<Reply>>,
    /// What the gate reports about its credentials.
    pub(crate) credentials: Mutex<Vec<CredentialReport>>,
    /// Whether the gate refuses the next change, and why.
    pub(crate) gate_refuses: Mutex<Option<bool>>,
    /// A target that never answers.
    pub(crate) stuck: Mutex<Option<String>>,
    /// Changes that the gate was asked to make.
    pub(crate) acted: Mutex<u32>,
    /// Stop orders that arrived.
    pub(crate) stops: Mutex<Vec<String>>,
}

impl Sim {
    pub(crate) fn new(health: HealthAnswer) -> Self {
        Self {
            identity: Mutex::new(identity("program")),
            health: Mutex::new(Some(health)),
            mode: Mutex::new(Mode::Honest),
            received: Mutex::default(),
            executed: Mutex::default(),
            used: Mutex::default(),
            enquiries: Mutex::default(),
            enquiry_answer: Mutex::new(None),
            stops: Mutex::default(),
            acted: Mutex::default(),
            stuck: Mutex::new(None),
            credentials: Mutex::default(),
            gate_refuses: Mutex::new(None),
            answer: Mutex::new(None),
            files: Mutex::default(),
            sent_files: Mutex::default(),
            messages: Mutex::default(),
            written: Mutex::default(),
        }
    }

    pub(crate) fn set(&self, mode: Mode) {
        *self.mode.lock().unwrap() = mode;
    }

    pub(crate) fn payments(&self) -> usize {
        self.executed.lock().unwrap().len()
    }

    /// The checks of program and gate for money; false refuses.
    fn admits(&self, request: &Exchange) -> bool {
        let (Some(instruction), Some(permit)) = (&request.instruction, &request.permit) else {
            return false;
        };
        let program = identity("program");
        let wanted = Wanted {
            program: &program,
            connector: &request.connector_id,
            operation: &request.operation,
            request_key: &request.request_key,
        };
        let now = Instant::from_unix_millis(crate::world::START).unwrap();
        let fits = trust().order(wanted, instruction, permit, now).is_some();
        fits && !self.used.lock().unwrap().contains(permit)
    }

    fn answer(&self, request: &Exchange, mode: Mode) -> Reply {
        match mode {
            Mode::NotSent => return reply(Class::NotSent, Some(Detail::ConnectFailed)),
            Mode::Busy => {
                let mut busy = reply(Class::Busy, Some(Detail::ExternalBusy));
                busy.statement = Self::seen(request, SeenResult::NotExecuted, "-");
                return busy;
            }
            _ => {}
        }
        let money = request.instruction.is_some();
        if money && !self.admits(request) {
            return reply(Class::NotSent, Some(Detail::PermitInvalid));
        }
        if let Some(permit) = &request.permit {
            self.used.lock().unwrap().push(permit.clone());
            self.executed
                .lock()
                .unwrap()
                .push(request.request_key.clone());
        }
        let reference = format!("EXT-{}", request.request_number);
        let mut done = reply(Class::Done, None);
        done.statement = Self::seen(request, SeenResult::Executed, &reference);
        done.external_ref = Some(reference);
        match mode {
            Mode::OtherInstruction => {
                let other = (
                    "another instruction",
                    request.permit.as_deref().unwrap_or(""),
                );
                let text = outcome(&request.connector_id, other, SeenResult::Executed, "EXT-0");
                done.statement = Some(text);
                done.external_ref = Some("EXT-0".to_owned());
            }
            Mode::OtherReference => done.external_ref = Some("EXT-999".to_owned()),
            Mode::NoStatement => done.statement = None,
            Mode::Huge => {
                done.content = vec![kit_contract::PersonalText::new("x".repeat(4 << 20))];
            }
            _ => {}
        }
        done
    }

    fn seen(request: &Exchange, result: SeenResult, reference: &str) -> Option<String> {
        let instruction = request.instruction.as_deref()?;
        let permit = request.permit.as_deref()?;
        let both = (instruction, permit);
        Some(outcome(&request.connector_id, both, result, reference))
    }
}

pub(crate) fn credential(
    name: &str,
    fingerprint: &str,
    state: ConnectorCredentialState,
) -> CredentialReport {
    CredentialReport {
        name: name.to_owned(),
        format: "client_certificate".to_owned(),
        fingerprint: fingerprint.to_owned(),
        state,
        valid_from: None,
        expires_at: None,
        tested_at: None,
        change_id: None,
        second_possible: true,
    }
}

impl Sim {
    fn gate<T>(&self, value: T) -> GateAnswer<T> {
        *self.acted.lock().unwrap() += 1;
        match *self.gate_refuses.lock().unwrap() {
            None => GateAnswer::Done(value),
            Some(true) => GateAnswer::Unsigned,
            Some(false) => GateAnswer::Refused,
        }
    }
}

impl Program for Sim {
    fn identity(&self) -> String {
        self.identity.lock().unwrap().clone()
    }

    fn health(&self) -> Later<'_, Option<HealthAnswer>> {
        let answer = self.health.lock().unwrap().clone();
        Box::pin(async move { answer })
    }

    fn send(&self, request: Exchange) -> Later<'_, Option<Reply>> {
        let mode = *self.mode.lock().unwrap();
        self.received.lock().unwrap().push(request.clone());
        let stuck =
            request.target_ref.is_some() && *self.stuck.lock().unwrap() == request.target_ref;
        Box::pin(async move {
            if stuck {
                pending::<()>().await;
            }
            match mode {
                Mode::Silent => pending().await,
                Mode::Slow(millis) => tokio::time::sleep(Duration::from_millis(millis)).await,
                _ => {}
            }
            let given = self.answer.lock().unwrap().clone();
            let answer = given.unwrap_or_else(|| self.answer(&request, mode));
            (mode != Mode::Lost).then_some(answer)
        })
    }

    fn read_callback(&self, raw: Raw) -> Later<'_, Option<Reading>> {
        let sealed = raw.sealed_parts.concat();
        let found = self.messages.lock().unwrap().clone();
        let found = found.into_iter().find(|(key, _)| *key == sealed);
        Box::pin(async move { found.map(|(_, reading)| reading) })
    }

    fn write_answer(
        &self,
        _: String,
        answer: ConnectorInboundAnswer,
    ) -> Later<'_, Option<HttpAnswer>> {
        let mut written = self.written.lock().unwrap();
        written.push(answer);
        let body = format!("YW5zd2Vy{}", "AAAA".repeat(written.len()));
        Box::pin(async move {
            Some(HttpAnswer {
                status: 200,
                headers: Vec::new(),
                body_parts: vec![body],
            })
        })
    }

    fn list_files(&self, _: String, _: String) -> Later<'_, Option<Vec<ListedFile>>> {
        let listed = self
            .files
            .lock()
            .unwrap()
            .iter()
            .map(|f| f.0.clone())
            .collect();
        Box::pin(async move { Some(listed) })
    }

    fn fetch_file(&self, _: String, name: String) -> Later<'_, Option<Vec<String>>> {
        Box::pin(async move { Some(vec![name]) })
    }

    /// The sealed content of a test file is its name; `None` reads for ever.
    fn read_file(&self, _: String, _: String, sealed: Vec<String>) -> Later<'_, Option<FileRead>> {
        let found = self
            .files
            .lock()
            .unwrap()
            .iter()
            .find(|f| f.0.name == sealed[0] || crate::calls::base64(&f.0.name) == sealed[0])
            .cloned();
        Box::pin(async move {
            match found {
                Some((_, Some(read))) => Some(read),
                Some((_, None)) => pending().await,
                None => None,
            }
        })
    }

    fn put_file(
        &self,
        _: String,
        name: String,
        lines: Vec<Exchange>,
    ) -> Later<'_, Option<Vec<Reply>>> {
        let mode = *self.mode.lock().unwrap();
        self.sent_files.lock().unwrap().push((name, lines.clone()));
        Box::pin(async move {
            // The gate compares every line before anything of the file leaves.
            if !lines.iter().all(|line| self.admits(line)) {
                let refused = reply(Class::NotSent, Some(Detail::PermitInvalid));
                return Some(vec![refused; lines.len()]);
            }
            let mut answers = Vec::new();
            for line in &lines {
                self.used.lock().unwrap().extend(line.permit.clone());
                self.executed.lock().unwrap().push(line.request_key.clone());
                let mut taken = reply(Class::Accepted, None);
                taken.statement = Self::seen(line, SeenResult::Unknown, "-");
                answers.push(taken);
            }
            (mode != Mode::Lost).then_some(answers)
        })
    }

    fn credentials(&self, _: String) -> Later<'_, Option<Vec<CredentialReport>>> {
        let held = self.credentials.lock().unwrap().clone();
        Box::pin(async move { Some(held) })
    }

    fn change_credential(
        &self,
        _: String,
        name: String,
        _: ConnectorCredentialAction,
        change_id: String,
    ) -> Later<'_, Option<GateAnswer<CredentialReport>>> {
        let mut made = credential(&name, "cd:34", ConnectorCredentialState::Prepared);
        made.change_id = Some(change_id);
        let answer = self.gate(made);
        Box::pin(async move { Some(answer) })
    }

    fn put_target(&self, _: String, _: NewTarget) -> Later<'_, Option<GateAnswer<String>>> {
        let answer = self.gate("cHVibGlj".to_owned());
        Box::pin(async move { Some(answer) })
    }

    fn test_target(&self, _: String, _: String) -> Later<'_, Option<GateAnswer<()>>> {
        let answer = self.gate(());
        Box::pin(async move { Some(answer) })
    }

    fn remove_target(&self, _: String, _: String) -> Later<'_, Option<GateAnswer<()>>> {
        let answer = self.gate(());
        Box::pin(async move { Some(answer) })
    }

    fn stop(&self, statement: String) -> Later<'_, bool> {
        self.stops.lock().unwrap().push(statement);
        Box::pin(async { true })
    }

    fn enquire(&self, inquiry: Inquiry) -> Later<'_, Option<Reply>> {
        self.enquiries.lock().unwrap().push(inquiry);
        let answer = self.enquiry_answer.lock().unwrap().clone();
        Box::pin(async move { answer })
    }
}
