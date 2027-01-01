// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The sample as a connector program: each operation through the SDK.

use kit_connector::{
    Attest, CallbackRead, CallbackSecret, CallbackSeen, Class, Earlier, Envelope, FileError,
    FileHeader, FileLine, Finding, Gate, Health, Manifest, Outcome, Program, RawCallback,
    read_callback, safe_name,
};
use serde_json::{Map, Value, json};

use super::ops::{
    Asked, CheckPayee, CollectDebit, CreateTransfer, DeclineRequest, FindCustomer, GetBalance,
    GetPayment, GetStatement, GetStatus, PlaceHold, ReleaseHold, RequestReturn, Send, SendPayment,
};
use super::{Fault, files};
use crate::subject::{Expect, Request, Setup, Subject};

pub(super) struct Sample {
    program: Program,
    fault: Option<Fault>,
    callbacks: CallbackSecret,
    log: Vec<String>,
    attempts: u64,
}

/// Calls the function of the SDK for the operation of the request.
macro_rules! of_operation {
    ($name:expr, $call:ident) => {
        match $name {
            "SendPayment" => $call!(SendPayment),
            "CollectDebit" => $call!(CollectDebit),
            "CreateTransfer" => $call!(CreateTransfer),
            "GetPayment" => $call!(GetPayment),
            "CheckPayee" => $call!(CheckPayee),
            "RequestReturn" => $call!(RequestReturn),
            "DeclineRequest" => $call!(DeclineRequest),
            "GetStatement" => $call!(GetStatement),
            "GetBalance" => $call!(GetBalance),
            "FindCustomer" => $call!(FindCustomer),
            "PlaceHold" => $call!(PlaceHold),
            "ReleaseHold" => $call!(ReleaseHold),
            "Send" => $call!(Send),
            _ => $call!(GetStatus),
        }
    };
}

fn seen(body: &Map<String, Value>) -> Option<Vec<CallbackSeen>> {
    let text = |name: &str| body.get(name).and_then(Value::as_str).map(str::to_owned);
    Some(vec![CallbackSeen {
        name: text("name")?,
        request_key: text("request_key"),
        external_ref: text("external_ref"),
        content: body.clone(),
    }])
}

impl Sample {
    pub(super) fn new(manifest: Manifest, fault: Option<Fault>, setup: Setup) -> Self {
        let program = Program::new(manifest, &setup.connector_id, setup.trust);
        Self {
            program: program.signing(setup.signing),
            fault,
            callbacks: setup.callbacks,
            log: Vec::new(),
            attempts: 0,
        }
    }

    fn asked(&mut self, request: &Request) -> Asked {
        self.attempts = self.attempts.saturating_add(1);
        Asked {
            request: request.clone(),
            fault: self.fault,
            attempt: self.attempts,
        }
    }

    /// The statements of a hold and of a name check, from the facts of the answer.
    fn attest(&self, request: &Request, outcome: &mut Outcome<Value>, now_ms: u64) {
        let field = |name: &str| request.fields.get(name);
        let text = |name: &str| field(name).and_then(Value::as_str).unwrap_or_default();
        let content = outcome.content.clone().unwrap_or_default();
        let said = |name: &str| {
            content
                .get(name)
                .and_then(Value::as_str)
                .unwrap_or_default()
        };
        let facts = match request.operation {
            "PlaceHold" => Attest::Hold {
                account: &request.account,
                movement: text("movement"),
                amount: field("hold_amt").and_then(Value::as_u64).unwrap_or(0),
                currency: text("hold_ccy"),
                until_ms: field("until").and_then(Value::as_u64).unwrap_or(0),
            },
            "CheckPayee" => Attest::Payee {
                to: &request.account,
                name: said("registered_name"),
                result: said("result"),
            },
            _ => return,
        };
        self.program.attest(outcome, &facts, now_ms);
    }

    fn logged(&mut self, operation: &str, class: Class) {
        self.log.push(format!("{operation} {class:?}"));
    }
}

impl Subject for Sample {
    fn describe(&self) -> &Manifest {
        self.program.describe()
    }

    fn configure(&mut self, version: &str, document: &Map<String, Value>) -> Vec<Finding> {
        self.program.configure(version, document)
    }

    fn health(&mut self, deep: bool, now_ms: u64, gate: &mut dyn Gate) -> Health {
        let mut health = self.program.health(deep, now_ms, gate);
        if self.fault == Some(Fault::HealthAlwaysOk) {
            health.state = "ok";
        }
        health
    }

    fn execute(
        &mut self,
        envelope: &Envelope,
        request: &Request,
        statements: Option<(&str, &str)>,
        now_ms: u64,
        gate: &mut dyn Gate,
    ) -> Outcome<Value> {
        let asked = self.asked(request);
        macro_rules! run {
            ($operation:ty) => {
                self.program
                    .execute::<$operation>(envelope, &asked, statements, now_ms, gate)
            };
        }
        let mut outcome = of_operation!(request.operation, run);
        self.attest(request, &mut outcome, now_ms);
        self.logged(request.operation, outcome.class);
        outcome
    }

    fn enquire(
        &mut self,
        envelope: &Envelope,
        request: &Request,
        earlier: Earlier,
        now_ms: u64,
        gate: &mut dyn Gate,
    ) -> Outcome<Value> {
        let asked = self.asked(request);
        macro_rules! run {
            ($operation:ty) => {
                self.program
                    .enquire::<$operation>(envelope, Some(&asked), earlier, now_ms, gate)
            };
        }
        let outcome = of_operation!(request.operation, run);
        self.logged(request.operation, outcome.class);
        outcome
    }

    fn read_callback(&self, raw: &RawCallback) -> CallbackRead {
        if self.fault == Some(Fault::TrustsSender) {
            let body = kit_connector::strict(&raw.body, 1 << 20);
            return CallbackRead {
                sender_proven: true,
                reason: None,
                message_id: raw.headers.get(1).map(|h| h.1.clone()),
                callbacks: body.and_then(|b| seen(&b)).unwrap_or_default(),
                masked_body: String::new(),
            };
        }
        read_callback(raw, &self.callbacks, seen)
    }

    fn write_answer(&self, name: &str, content: &Map<String, Value>) -> Option<(u16, Vec<u8>)> {
        let result = content.get("result").and_then(Value::as_str);
        (name == "PayeeCheckRequested").then(|| {
            let body = json!({"result": result.unwrap_or("not_possible")});
            (200, body.to_string().into_bytes())
        })
    }

    fn read_file(
        &self,
        kind: &str,
        bytes: &[u8],
        expect: &Expect,
    ) -> Result<(FileHeader, Vec<FileLine>), Vec<FileError>> {
        let read = files::parse(kind, bytes).map_err(|fault| vec![fault])?;
        if self.fault == Some(Fault::SumsUnchecked) {
            return Ok(read);
        }
        files::checked(read, expect)
    }

    fn write_file(&self, kind: &str, header: &FileHeader, lines: &[FileLine]) -> Vec<u8> {
        files::written(kind, header, lines)
    }

    fn accepts_name(&self, name: &str) -> bool {
        safe_name(name)
    }

    fn log(&self) -> Vec<String> {
        self.log.clone()
    }
}
