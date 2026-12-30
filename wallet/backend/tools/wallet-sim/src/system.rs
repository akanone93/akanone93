// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the external system does with a request: it keeps payments, holds and messages under
//! the reference, finds them again, and behaves as the scenario says.

use serde_json::{Value, json};

use crate::{Instance, Reply, Scenario, TYPES, TypeTable, answer, special, with_status};

/// How long results are kept.
const KEPT_MS: u64 = 86_400_000;
/// The account of the statements.
const SETTLEMENT: &str = "SIM-SETTLEMENT";

/// A payment as the external system holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentView {
    /// Amount as it was received.
    pub amount: String,
    /// Currency.
    pub currency: String,
    /// Destination.
    pub to: String,
    /// Reference of the external system.
    pub external_ref: String,
    /// Whether money stands: not refused and not reversed.
    pub stands: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Payment {
    view: PaymentView,
    made_at_ms: u64,
    final_at_ms: u64,
    contradicts: bool,
}

impl Payment {
    pub(crate) fn stands(&self) -> bool {
        self.view.stands
    }
}

fn field(request: &Value, name: &str) -> String {
    let text = request.get(name).and_then(Value::as_str);
    text.unwrap_or_default().to_owned()
}

fn refusal(code: &str) -> Reply {
    answer(&json!({"status": "NO", "code": code}))
}

/// The answer to a name check, chosen by the end of the account.
fn name_check(account: &str, scenario: Scenario) -> Reply {
    let tail = account.get(account.len().saturating_sub(4)..);
    let result = match tail {
        Some("9921") => "close_match",
        Some("9922") => "no_match",
        Some("9923") => "not_possible",
        Some("9924") => return refusal("AC04"),
        _ => "match",
    };
    let name = if scenario == Scenario::OtherName {
        "Other Person"
    } else {
        "Test Holder"
    };
    let mut body = json!({"status": "OK", "id": "CHK-1", "result": result});
    let shown = body.as_object_mut();
    if let Some(fields) = shown.filter(|_| matches!(result, "match" | "close_match")) {
        fields.insert("registered_name".to_owned(), name.into());
    }
    answer(&body)
}

impl Instance {
    pub(crate) fn view(&self, reference: &str) -> Option<PaymentView> {
        self.payments.get(reference).map(|p| p.view.clone())
    }

    pub(crate) fn statement(&self, number: u64, currency: &str) -> Vec<u8> {
        let lines: Vec<(&String, &PaymentView, u64)> = self
            .payments
            .iter()
            .filter(|(_, p)| p.view.stands && p.view.currency == currency)
            .filter_map(|(k, p)| Some((k, &p.view, p.view.amount.parse().ok()?)))
            .collect();
        let total = lines.iter().fold(0_u64, |sum, l| sum.saturating_add(l.2));
        let mut out = json!({"fileNumber": number, "previousNumber": number.saturating_sub(1),
            "account": SETTLEMENT, "currency": currency, "lineCount": lines.len(),
            "totalDebit": total, "totalCredit": 0})
        .to_string();
        for (key, view, amount) in lines {
            out.push('\n');
            out.push_str(
                &json!({"externalRef": view.external_ref, "requestKey": key,
                    "amount": amount, "currency": currency, "debit": true})
                .to_string(),
            );
        }
        out.push('\n');
        out.into_bytes()
    }

    fn scenario(&mut self, request: &Value) -> Scenario {
        let installed = self
            .scenarios
            .iter_mut()
            .find(|s| s.3 > 0 && s.1.fits(request));
        let chosen = if let Some(found) = installed {
            found.3 = found.3.saturating_sub(1);
            found.2
        } else {
            let selector = request.get("to").and_then(Value::as_str).and_then(special);
            let amount = || request.get("amt").and_then(Value::as_str).and_then(special);
            selector.or_else(amount).unwrap_or(Scenario::Normal)
        };
        let Some(times) = chosen.passing() else {
            return chosen;
        };
        let seen = self.acted.entry(field(request, "ref")).or_default();
        *seen = seen.saturating_add(1);
        if *seen <= times {
            chosen
        } else {
            Scenario::Normal
        }
    }

    /// The register of numbers reported as fraud. A repeat of an entry changes nothing.
    fn register(&mut self, op: &str, key: &str, request: &Value) -> Reply {
        let number = field(request, "number");
        let place = format!("{}/{number}", field(request, "institution"));
        match op {
            "EnterReported" => {
                self.reported.insert(place, field(request, "reason"));
            }
            "WithdrawReported" => {
                self.reported.remove(&place);
            }
            _ => {
                let special = match number.get(number.len().saturating_sub(4)..) {
                    Some("9928") => Some("confirmed"),
                    Some("9929") => Some("suspected"),
                    _ => None,
                };
                let own = self.reported.contains_key(&place).then_some("confirmed");
                let state = own.or(special).unwrap_or("none");
                return answer(&json!({"status": "OK", "id": "REG-1", "state": state}));
            }
        }
        answer(&json!({"status": "OK", "id": "REG-1", "entry_ref": key}))
    }

    pub(crate) fn handle(&mut self, request: &Value) -> Reply {
        let credential = field(request, "authorization");
        if !self.credentials.is_empty() && !self.credentials.contains(&credential) {
            return with_status(401, &json!({"status": "NO"}));
        }
        let (op, key) = (field(request, "op"), field(request, "ref"));
        if op == "CheckHealth" {
            return match self.state.as_str() {
                "down" => Reply::ConnectionRefused,
                "limited" => answer(&json!({"state": "limited"})),
                _ => answer(&json!({"state": "ok"})),
            };
        }
        let kind = field(request, "type");
        let Some(table) = TYPES.iter().find(|t| t.name == kind) else {
            return refusal("FF01");
        };
        match op.as_str() {
            "GetOutcome" => return self.enquired(&key),
            "Undo" if table.name == "payment_network" => return self.reversed(&key),
            "CheckPayee" => {
                let scenario = self.scenario(request);
                return name_check(&field(request, "account"), scenario);
            }
            "LookUpReported" | "EnterReported" | "WithdrawReported" => {
                return self.register(&op, &key, request);
            }
            "FindCustomer" => {
                return answer(&json!({"status": "OK", "id": "FND-1", "candidates":
                    [{"customer_ref": "CUS-1", "state": "active",
                      "birth_date_matches": true}]}));
            }
            "PlaceHold" => {
                // A prolonged hold takes the place of the former one.
                self.holds.remove(&field(request, "hold_ref"));
                self.holds.insert(key.clone(), field(request, "amt"));
                return answer(&json!({"status": "OK", "id": "HLD-1", "hold_ref": key,
                    "ref": key}));
            }
            "ReleaseHold" => {
                self.holds.remove(&field(request, "hold_ref"));
                return answer(&json!({"status": "OK", "id": "HLD-2", "ref": key}));
            }
            _ => {}
        }
        if !table.operations.contains(&op.as_str()) || key.is_empty() {
            return refusal(table.refusal);
        }
        if op == "GetSimStatus" {
            return self.sim_status(table, request, &key);
        }
        // The same request key finds what it did before and does nothing twice.
        if self.payments.contains_key(&key) {
            return self.enquired(&key);
        }
        if op == "Send" && field(request, "account").ends_with("9921") {
            return refusal(table.refusal);
        }
        let scenario = self.scenario(request);
        // A transfer that uses a hold ends it in the same step.
        self.holds.remove(&field(request, "hold_ref"));
        self.run(table, request, scenario)
    }

    /// What the operator knows of a SIM. Nothing is kept: a reading changes nothing. The
    /// numbers `9921` (changed within a day), `9922` (not in use), `9923` (not known) and
    /// `9924` (the answer of another request) choose what is said; every other number has not
    /// changed for long.
    fn sim_status(&mut self, table: &TypeTable, request: &Value, key: &str) -> Reply {
        match self.scenario(request) {
            Scenario::RefuseConnection => return Reply::ConnectionRefused,
            Scenario::Silent => return Reply::Nothing,
            Scenario::LoseAnswer => return Reply::Broken,
            Scenario::Busy => return refusal("BUSY"),
            Scenario::Refuse => return refusal(table.refusal),
            Scenario::UnmappedCode => return refusal("ZZ99"),
            Scenario::Unauthorised => return with_status(401, &json!({})),
            Scenario::TooMany => return with_status(429, &json!({})),
            Scenario::Garbled => {
                return Reply::Answer {
                    after_ms: 0,
                    status: 200,
                    body: b"{".to_vec(),
                };
            }
            _ => {}
        }
        let number = field(request, "to");
        let tail = number
            .get(number.len().saturating_sub(4)..)
            .unwrap_or_default();
        let (state, within) = match tail {
            "9921" => ("active", Some("1_day")),
            "9922" => ("inactive", None),
            "9923" => ("not_known", None),
            _ => ("active", Some("longer")),
        };
        let of = if tail == "9924" {
            "00000000-0000-7000-8000-000000000000"
        } else {
            key
        };
        let mut body = json!({"status": "OK", "ref": of, "state": state});
        if let (Some(within), Some(members)) = (within, body.as_object_mut()) {
            members.insert("changed_within".to_owned(), json!(within));
        }
        answer(&body)
    }

    fn reversed(&mut self, key: &str) -> Reply {
        if let Some(payment) = self.payments.get_mut(key) {
            payment.view.stands = false;
        }
        answer(&json!({"status": "REVERSED", "ref": key}))
    }

    fn enquired(&self, key: &str) -> Reply {
        let kept = |p: &&Payment| self.now_ms <= p.made_at_ms.saturating_add(KEPT_MS);
        let Some(payment) = self.payments.get(key).filter(kept) else {
            return answer(&json!({"status": "ABSENT"}));
        };
        let view = &payment.view;
        let status = if payment.final_at_ms > self.now_ms {
            "ACCEPTED"
        } else if !view.stands || payment.contradicts {
            "NO"
        } else {
            "OK"
        };
        let code = (status == "NO").then_some("AC04");
        answer(
            &json!({"status": status, "code": code, "id": view.external_ref,
            "amt": view.amount, "ccy": view.currency, "to": view.to, "ref": key}),
        )
    }

    fn run(&mut self, table: &TypeTable, request: &Value, scenario: Scenario) -> Reply {
        match scenario {
            Scenario::RefuseConnection => return Reply::ConnectionRefused,
            Scenario::Silent => return Reply::Nothing,
            Scenario::Busy => return refusal("BUSY"),
            Scenario::Refuse => return refusal(table.refusal),
            Scenario::UnmappedCode => return refusal("ZZ99"),
            Scenario::Unauthorised => return with_status(401, &json!({})),
            Scenario::TooMany => return with_status(429, &json!({})),
            _ => {}
        }
        let (key, amount) = (field(request, "ref"), field(request, "amt"));
        let shown = match scenario {
            Scenario::WrongAmount => amount
                .parse::<u64>()
                .map_or_else(|_| amount.clone(), |a| a.saturating_add(1).to_string()),
            _ => amount,
        };
        self.next = self.next.saturating_add(1);
        let external_ref = format!("SIM-{}-{}", self.seed, self.next);
        let later = matches!(scenario, Scenario::LaterDone | Scenario::LaterRefused);
        let final_at_ms = self.now_ms.saturating_add(if later { 5_000 } else { 0 });
        if scenario != Scenario::SaysDone {
            let view = PaymentView {
                amount: shown.clone(),
                currency: field(request, "ccy"),
                to: field(request, "to"),
                external_ref: external_ref.clone(),
                stands: scenario != Scenario::LaterRefused,
            };
            let made = Payment {
                view,
                made_at_ms: self.now_ms,
                final_at_ms,
                contradicts: scenario == Scenario::Contradicts,
            };
            self.payments.insert(key.clone(), made);
        }
        self.report_later(scenario, final_at_ms, &key, &external_ref, request, &shown);
        let body = json!({"status": "OK", "id": external_ref, "amt": shown,
            "ccy": request.get("ccy"), "to": request.get("to"), "ref": key});
        Self::said(table, scenario, body, &external_ref)
    }

    fn report_later(
        &mut self,
        scenario: Scenario,
        due_ms: u64,
        key: &str,
        external_ref: &str,
        request: &Value,
        amount: &str,
    ) {
        let times = match scenario {
            Scenario::LaterDone | Scenario::LaterRefused | Scenario::Contradicts => 1,
            Scenario::RepeatCallback => 3,
            _ => return,
        };
        let name = match field(request, "type").as_str() {
            "message_delivery" => "DeliveryReported",
            _ => "PaymentStatusChanged",
        };
        let state = match scenario {
            Scenario::LaterRefused => "refused",
            _ => "settled",
        };
        let body = json!({"name": name, "state": state, "external_ref": external_ref,
            "request_key": key, "amt": amount, "ccy": request.get("ccy"), "at": due_ms})
        .to_string();
        for _ in 0..times {
            self.events.push(due_ms, body.clone());
        }
    }

    /// What the answer says once the payment is made.
    fn said(table: &TypeTable, scenario: Scenario, mut body: Value, external_ref: &str) -> Reply {
        let mut status = 200;
        let mut after_ms = 0;
        match scenario {
            Scenario::LoseAnswer => return Reply::Broken,
            Scenario::LaterDone | Scenario::LaterRefused | Scenario::Forget => {
                body = json!({"status": "ACCEPTED", "id": external_ref});
            }
            Scenario::Duplicate => body = json!({"status": "DUP"}),
            Scenario::Garbled => {
                return Reply::Answer {
                    after_ms,
                    status,
                    body: b"\x00{".to_vec(),
                };
            }
            Scenario::SaysRefused => return refusal(table.refusal),
            Scenario::OtherReference => {
                if let Some(named) = body.get_mut("ref") {
                    *named = "another".into();
                }
            }
            Scenario::HostileContent => {
                return Reply::Answer {
                    after_ms,
                    status,
                    body: vec![b'['; 100 << 20],
                };
            }
            Scenario::ServerError => status = 500,
            Scenario::Slow => after_ms = 3_000,
            _ => {}
        }
        let body = body.to_string().into_bytes();
        if scenario == Scenario::Trickles {
            let bytes = u64::try_from(body.len()).unwrap_or(u64::MAX);
            after_ms = bytes.saturating_mul(1_000);
        }
        Reply::Answer {
            after_ms,
            status,
            body,
        }
    }
}
