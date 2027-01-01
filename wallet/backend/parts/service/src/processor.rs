// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The certified card processor behind its connector, as `cards` asks it. The contents are those
//! of the connector type `card_processor`. An answer that cannot be read confirms nothing.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use cards::ports::{
    CardProcessor, Filed, Filing, Issue, Issued, Later, ProcessorControls, Proof, Replaced, Said,
    Session,
};
use kit_contract::{UuidText, Value};
use kit_ids::{Clock as _, Instant, PartyId, SystemClock};
use kit_money::{Currency, Money};
use kit_program::ask::NotDone;
use serde_json::{Map, json};

use standing::absent_boxed;

use crate::net::{Class, Kind, Net, Outward, step, text};

/// The purposes that the contract gives to the operations of the type.
const ISSUE: &str = "card_issue";
const SERVICE: &str = "card_service";
/// The purpose under which `parties` gives the address of a holder.
const ADDRESS: &str = "card_issue";
/// The most lines of an address, and the most characters of one.
const LINES: usize = 4;
const LINE: usize = 70;

pub(crate) struct Processor {
    pub(crate) net: Arc<Net>,
    /// Where an address lies that names no country.
    pub(crate) country: String,
}

/// The parts of a postal address by their code.
type Parts = BTreeMap<String, String>;

/// What was done, as far as the other side has said it; `read` takes the content.
fn done<T>(
    said: Result<crate::net::Said, NotDone>,
    read: impl FnOnce(&Value) -> Option<T>,
) -> Said<T> {
    match said {
        Ok(said) => match said.class {
            Class::Done => read(&said.content).map_or(Said::Unconfirmed, Said::Done),
            Class::Refused => Said::Refused,
            Class::Accepted => Said::Unconfirmed,
        },
        Err(_) => Said::Unconfirmed,
    }
}

/// An amount as the connector contract writes it.
fn money(amount: Money) -> Value {
    json!({"currency_code": amount.currency().code(),
        "minor_units": amount.minor_units().to_string()})
}

fn read_money(value: &Value) -> Option<Money> {
    let currency = Currency::parse(&text(value, "currency_code")?).ok()?;
    let minor = text(value, "minor_units")?.parse().ok()?;
    Some(Money::new(currency, minor))
}

/// The postal address of a party as the contract writes it; nothing if it does not fit.
fn address(mut parts: Parts, country: &str) -> Option<Value> {
    let mut whole = Map::new();
    for name in ["city", "region", "postal_code"] {
        if let Some(part) = parts.remove(name) {
            whole.insert(name.to_owned(), part.into());
        }
    }
    let country = parts
        .remove("country")
        .unwrap_or_else(|| country.to_owned());
    whole.insert("country".to_owned(), country.into());
    let lines: Vec<String> = parts.into_values().collect();
    let fits =
        (1..=LINES).contains(&lines.len()) && lines.iter().all(|line| line.chars().count() <= LINE);
    whole.insert("lines".to_owned(), lines.into());
    fits.then_some(Value::Object(whole))
}

fn issued(connector: &str, answer: &Value) -> Option<Issued> {
    Some(Issued {
        connector: connector.to_owned(),
        card_ref: text(answer, "card_ref")?,
        last_four: text(answer, "last_four")?,
        expiry_month: text(answer, "expiry_month")?,
        scheme: text(answer, "scheme")?,
    })
}

fn session(answer: &Value) -> Option<Session> {
    let found = answer.get("session")?;
    Some(Session {
        token: text(found, "session_token")?,
        expires_at: Instant::parse(&text(found, "expires_at")?).ok()?,
    })
}

/// The end of a day that the scheme names as its last one.
fn end_of(day: &str) -> Option<Instant> {
    Instant::parse(&format!("{day}T23:59:59.000Z")).ok()
}

fn filed(answer: &Value, complete: bool) -> Option<Filed> {
    let deadline = match answer.get("evidence_due") {
        None | Some(Value::Null) => None,
        Some(day) => Some(end_of(day.as_str()?)?),
    };
    Some(Filed {
        reference: text(answer, "dispute_ref")?,
        deadline,
        complete,
    })
}

/// Whether this token of a phone wallet works on the card.
fn holds(answer: &Value, token: &str) -> Option<bool> {
    let tokens = answer.get("tokens")?.as_array()?;
    Some(tokens.iter().any(|one| {
        text(one, "token_ref").as_deref() == Some(token)
            && matches!(text(one, "state").as_deref(), Some("active" | "suspended"))
    }))
}

impl Processor {
    async fn ask(
        &self,
        operation: &str,
        purpose: &str,
        key: Option<UuidText>,
        content: Value,
    ) -> Result<crate::net::Said, NotDone> {
        // Without a key of the step each call is a new one: what is set again is set again, and
        // no answer to an earlier call stands for it.
        let key = key.or_else(|| self.net.fresh()).ok_or(NotDone::NotSent)?;
        let what = Outward {
            kind: Kind::CardProcessor,
            operation,
            purpose,
            owner: None,
            consent: None,
        };
        self.net.outward(what, &key, &content).await
    }

    async fn serve(&self, operation: &str, key: Option<UuidText>, content: Value) -> Said<()> {
        done(self.ask(operation, SERVICE, key, content).await, |_| {
            Some(())
        })
    }

    /// The address of one of these parties under its number, only if it is verified.
    async fn address(
        &self,
        parties: &[PartyId],
        reference: &str,
    ) -> Result<Option<Parts>, NotDone> {
        for party in parties {
            let found = self
                .net
                .address(&party.to_string(), ADDRESS, reference)
                .await?;
            if found.is_some() {
                return Ok(found);
            }
        }
        Ok(None)
    }

    /// Where the card goes; nothing if the place does not hold any more.
    async fn delivery(&self, order: &Issue) -> Result<Option<Value>, NotDone> {
        if let Some(branch) = &order.branch_code {
            return Ok(Some(json!({"branch_code": branch})));
        }
        let Some(reference) = &order.address_ref else {
            return Ok(Some(Value::Null));
        };
        let whose: Vec<PartyId> = [Some(order.holder), order.controller]
            .into_iter()
            .flatten()
            .collect();
        let parts = self.address(&whose, reference).await?;
        Ok(parts
            .and_then(|parts| address(parts, &self.country))
            .map(|address| json!({"address": address})))
    }

    async fn make(&self, order: &Issue) -> Said<Issued> {
        let Some(connector) = self.net.connector(Kind::CardProcessor) else {
            return Said::Unconfirmed;
        };
        let (Ok(delivery), Ok(key)) = (
            self.delivery(order).await,
            step(&["card", &order.key.to_string()]),
        ) else {
            return Said::Unconfirmed;
        };
        let Some(delivery) = delivery else {
            return Said::Refused;
        };
        let (operation, mut content) = if let Some(Replaced { card_ref, reason }) = &order.replaces
        {
            let keeps = !matches!(*reason, "lost" | "stolen");
            let content = json!({"card_ref": card_ref, "reason": reason,
                    "keep_old_until_active": keeps});
            ("ReplaceCard", content)
        } else {
            // The processor learns a name of the holder that means nothing elsewhere.
            let Some(holder) = self
                .net
                .pseudonym("card_processor", &order.holder.to_string())
            else {
                return Said::Unconfirmed;
            };
            let content = json!({"kind": order.kind, "form": order.form,
                    "product_code": order.product, "design_code": order.design,
                    "holder_key": holder, "name_on_card": order.name_on_card,
                    "funding": order.funding});
            ("IssueCard", content)
        };
        if let (Some(fields), false) = (content.as_object_mut(), delivery.is_null()) {
            fields.insert("delivery".to_owned(), delivery);
        }
        let said = self.ask(operation, ISSUE, Some(key), content).await;
        done(said, |answer| issued(connector, answer))
    }

    /// Ends an open approval at the processor without the word of the holder.
    fn answered<'a>(
        &'a self,
        approval_ref: &'a str,
        decision: &'static str,
        method: &'a str,
    ) -> Later<'a, Said<()>> {
        Box::pin(async move {
            let Ok(key) = step(&["online", decision, approval_ref]) else {
                return Said::Unconfirmed;
            };
            let content = json!({"approval_ref": approval_ref, "decision": decision,
                "method": method, "answered_at": SystemClock.now().to_string()});
            self.serve("AnswerOnlineApproval", Some(key), content).await
        })
    }

    async fn dispute(&self, filing: &Filing) -> Said<Filed> {
        let Ok(key) = step(&["dispute", &filing.key]) else {
            return Said::Unconfirmed;
        };
        // The documents are not with this program; the module tells staff to hand them in.
        let answers = (1_u8..).zip(&filing.answers);
        let answers: Vec<Value> = answers
            .map(|(place, code)| json!({"question": format!("q{place}"), "answer": code}))
            .collect();
        let content = json!({"action": "open", "clearing_ref": filing.clearing,
            "amount": money(filing.amount), "reason": filing.reason, "answers": answers,
            "evidence": []});
        let said = self.ask("RaiseDispute", SERVICE, Some(key), content).await;
        done(said, |answer| filed(answer, filing.evidence.is_empty()))
    }
}

/// The controls as the contract writes them.
fn controls(card_ref: &str, held: &ProcessorControls) -> Value {
    let [online, abroad, contactless, cash_machine, magnetic_stripe] = held.switches;
    let amount = |units| money(Money::new(held.currency, units));
    let [payment, day, month] = held.limits.map(|limit| limit.map(amount));
    let [stand_in_payment, stand_in_day] = held.stand_in.map(amount);
    json!({"card_ref": card_ref, "online": online, "abroad": abroad, "contactless": contactless,
        "cash_machine": cash_machine, "magnetic_stripe": magnetic_stripe,
        "limit_payment": payment, "limit_day": day, "limit_month": month,
        "blocked_categories": held.blocked_categories, "regions": held.regions,
        "blocked_merchants": held.blocked_merchants,
        "stand_in_payment_max": stand_in_payment, "stand_in_day_max": stand_in_day})
}

impl CardProcessor for Processor {
    fn issue<'a>(&'a self, order: &'a Issue) -> Later<'a, Said<Issued>> {
        Box::pin(self.make(order))
    }

    fn cash_outcome<'a>(&'a self, request_ref: &'a str) -> Later<'a, Said<Option<Money>>> {
        Box::pin(async move {
            let content = json!({ "request_ref": request_ref });
            let said = self.ask("GetCashOutcome", SERVICE, None, content).await;
            done(said, |answer| {
                // Only the two plain words count; a question that is still open confirms nothing.
                match text(answer, "state")?.as_str() {
                    "given" => read_money(answer.get("amount")?).map(Some),
                    "not_given" => Some(None),
                    _ => None,
                }
            })
        })
    }

    fn activate<'a>(&'a self, card_ref: &'a str, proof: &'a Proof) -> Later<'a, Said<()>> {
        let proof = match proof {
            Proof::LastFour(digits) => json!({"last_four": digits}),
            Proof::Component(read) => json!({"component_ref": read}),
        };
        let content = json!({"card_ref": card_ref, "proof": proof});
        Box::pin(self.serve("ActivateCard", None, content))
    }

    fn set_state<'a>(
        &'a self,
        card_ref: &'a str,
        state: &'a str,
        reason: &'a str,
    ) -> Later<'a, Said<()>> {
        let content = json!({"card_ref": card_ref, "state": state, "reason": reason});
        Box::pin(async move {
            let said = self.ask("SetCardState", SERVICE, None, content).await;
            // Only the state that was asked for counts.
            done(said, |answer| {
                (text(answer, "state").as_deref() == Some(state)).then_some(())
            })
        })
    }

    fn set_controls<'a>(
        &'a self,
        card_ref: &'a str,
        held: &'a ProcessorControls,
    ) -> Later<'a, Said<()>> {
        Box::pin(self.serve("SetControls", None, controls(card_ref, held)))
    }

    fn decline_online<'a>(&'a self, approval_ref: &'a str) -> Later<'a, Said<()>> {
        self.answered(approval_ref, "declined", "device")
    }

    fn fall_back<'a>(&'a self, approval_ref: &'a str, method: &'a str) -> Later<'a, Said<()>> {
        self.answered(approval_ref, "handed_over", method)
    }

    fn start_provisioning<'a>(
        &'a self,
        key: &'a str,
        card_ref: &'a str,
        phone_wallet: &'a str,
        device_data: &'a str,
    ) -> Later<'a, Said<String>> {
        Box::pin(async move {
            let Ok(key) = step(&["provisioning", key]) else {
                return Said::Unconfirmed;
            };
            let content = json!({"card_ref": card_ref, "phone_wallet": phone_wallet,
                "device_data": device_data});
            let said = self.ask("StartWalletProvisioning", SERVICE, Some(key), content);
            done(said.await, |answer| text(answer, "provisioning_data"))
        })
    }

    fn remove_token<'a>(&'a self, card_ref: &'a str, token_ref: &'a str) -> Later<'a, Said<()>> {
        let content = json!({"card_ref": card_ref, "token_ref": token_ref, "reason": "customer"});
        Box::pin(self.serve("RemoveToken", None, content))
    }

    /// The processor moves tokens itself when it replaces a card, so it is asked where they are.
    fn move_token<'a>(&'a self, token_ref: &'a str, card_ref: &'a str) -> Later<'a, Said<()>> {
        Box::pin(async move {
            let content = json!({"card_ref": card_ref});
            let said = self.ask("ListTokens", SERVICE, None, content).await;
            match done(said, |answer| holds(answer, token_ref)) {
                Said::Done(true) => Said::Done(()),
                Said::Done(false) | Said::Refused => Said::Refused,
                Said::Unconfirmed => Said::Unconfirmed,
            }
        })
    }

    fn raise_dispute<'a>(&'a self, filing: &'a Filing) -> Later<'a, Said<Filed>> {
        Box::pin(self.dispute(filing))
    }

    // The documents lie in the store of files, which this program does not read.
    absent_boxed! { Said::Unconfirmed =>
        add_evidence(&'a str, &'a [String]) -> Later<'a, Said<()>>;
    }

    fn withdraw_dispute<'a>(&'a self, reference: &'a str) -> Later<'a, Said<()>> {
        Box::pin(async move {
            let Ok(key) = step(&["withdraw", reference]) else {
                return Said::Unconfirmed;
            };
            let content = json!({"action": "withdraw", "dispute_ref": reference});
            self.serve("RaiseDispute", Some(key), content).await
        })
    }

    fn start_session<'a>(
        &'a self,
        card_ref: &'a str,
        pin: bool,
        lifetime: Duration,
    ) -> Later<'a, Said<Session>> {
        let operation = if pin {
            "StartPinChange"
        } else {
            "StartDetailsView"
        };
        let lifetime = format!("{} s", lifetime.as_secs());
        let content = json!({"card_ref": card_ref, "lifetime": lifetime});
        Box::pin(async move { done(self.ask(operation, SERVICE, None, content).await, session) })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    const fn said(class: Class, content: Value) -> crate::net::Said {
        crate::net::Said {
            class,
            content,
            reference: None,
        }
    }

    fn at<'a>(whole: &'a Value, place: &str) -> &'a Value {
        whole.pointer(place).unwrap()
    }

    fn parts(all: &[(&str, &str)]) -> Parts {
        let all = all.iter();
        all.map(|(code, text)| ((*code).to_owned(), (*text).to_owned()))
            .collect()
    }

    // Verifies: CRD-014.
    #[test]
    fn only_a_done_answer_that_can_be_read_makes_a_card() {
        let whole = json!({"card_ref": "c-1", "last_four": "0001", "expiry_month": "2029-12",
            "scheme": "sample", "state": "producing"});
        let read = |said| done(said, |answer| issued("switch", answer));
        let made = read(Ok(said(Class::Done, whole.clone())));
        assert!(matches!(made, Said::Done(card)
            if card.card_ref == "c-1" && card.connector == "switch"));
        assert_eq!(read(Ok(said(Class::Refused, whole.clone()))), Said::Refused);
        assert_eq!(
            read(Ok(said(Class::Accepted, whole.clone()))),
            Said::Unconfirmed
        );
        assert_eq!(read(Err(NotDone::NotSent)), Said::Unconfirmed);
        for field in ["card_ref", "last_four", "expiry_month", "scheme"] {
            let mut torn = whole.clone();
            torn.as_object_mut().unwrap().remove(field);
            assert_eq!(
                read(Ok(said(Class::Done, torn))),
                Said::Unconfirmed,
                "{field}"
            );
        }
    }

    // Verifies: CRD-012.
    #[test]
    fn an_address_fits_the_contract_or_no_card_is_sent() {
        let own = parts(&[
            ("city", "Town"),
            ("postal_code", "1000"),
            ("street", "Road 1"),
        ]);
        let wanted = json!({"city": "Town", "postal_code": "1000", "country": "XX",
            "lines": ["Road 1"]});
        assert_eq!(address(own, "XX"), Some(wanted));
        let abroad = parts(&[("country", "YY"), ("street", "Road 1")]);
        assert_eq!(at(&address(abroad, "XX").unwrap(), "/country"), "YY");
        assert_eq!(address(parts(&[("city", "Town")]), "XX"), None);
        assert_eq!(address(parts(&[("street", &"x".repeat(71))]), "XX"), None);
        let many = [("a", "1"), ("b", "2"), ("c", "3"), ("d", "4"), ("e", "5")];
        assert_eq!(address(parts(&many), "XX"), None);
    }

    // Verifies: CRD-049.
    #[test]
    fn the_processor_gets_every_control_with_its_currency() {
        let held = ProcessorControls {
            switches: [true, false, true, false, false],
            currency: kit_money::Currency::parse("XAF").unwrap(),
            limits: [Some(500), None, Some(0)],
            blocked_categories: vec!["gambling".to_owned()],
            regions: Vec::new(),
            blocked_merchants: Vec::new(),
            stand_in: [0, 0],
        };
        let sent = controls("c-1", &held);
        let nothing = json!({"currency_code": "XAF", "minor_units": "0"});
        assert_eq!(at(&sent, "/limit_payment/minor_units"), "500");
        assert_eq!(sent.get("limit_day").unwrap_or(&Value::Null), &Value::Null);
        for name in ["limit_month", "stand_in_payment_max", "stand_in_day_max"] {
            assert_eq!(sent.get(name), Some(&nothing), "{name}");
        }
        assert_eq!(
            (at(&sent, "/online"), at(&sent, "/abroad")),
            (&json!(true), &json!(false))
        );
        assert_eq!(
            (at(&sent, "/contactless"), at(&sent, "/magnetic_stripe")),
            (&json!(true), &json!(false))
        );
    }

    // Verifies: CRD-072.
    #[test]
    fn a_dispute_has_the_deadline_of_the_scheme_or_none_and_never_a_false_one() {
        let due = filed(
            &json!({"dispute_ref": "d-1", "evidence_due": "2027-02-01"}),
            true,
        );
        let due = due.unwrap();
        assert_eq!(
            due.deadline.unwrap().to_string(),
            "2027-02-01T23:59:59.000Z"
        );
        let open = filed(&json!({"dispute_ref": "d-1"}), false).unwrap();
        assert!(open.deadline.is_none() && !open.complete);
        assert!(filed(&json!({"dispute_ref": "d-1", "evidence_due": "soon"}), true).is_none());
        assert!(filed(&json!({"evidence_due": "2027-02-01"}), true).is_none());
    }

    // Verifies: CRD-065.
    #[test]
    fn a_token_has_moved_only_if_the_new_card_holds_it() {
        let held = json!({"tokens": [{"token_ref": "t-1", "state": "active"},
            {"token_ref": "t-2", "state": "removed"}]});
        assert_eq!(holds(&held, "t-1"), Some(true));
        assert_eq!(holds(&held, "t-2"), Some(false));
        assert_eq!(holds(&held, "t-3"), Some(false));
        assert_eq!(holds(&json!({}), "t-1"), None);
    }
}
