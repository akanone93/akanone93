// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The situations of the samples, made by the operations of the module itself.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use consent::{Answer, CASES, Outside, op};
use kit_contract::suite;
use kit_contract::testing::{Ask, PERSON};
use kit_contract::{Admitted, Approval, Caller, Declared, Wire};
use kit_ids::{Clock, ConsentId, Instant, PartyId};
use serde_json::{Value, json};

use crate::later::jobs_at;
use crate::retention::{Store, publish, retain, rules};
use crate::world::{World, call, partner};

/// The filter of an incident finds one person.
struct Finds;

impl Outside for Finds {
    fn tell_receiver<'a>(&'a self, _: &'a str, _: &'a str) -> Answer<'a, bool> {
        Box::pin(async { false })
    }
    fn build_copy<'a>(&'a self, _: &'a str, _: &'a [String]) -> Answer<'a, Option<String>> {
        Box::pin(async { None })
    }
    fn find_affected<'a>(
        &'a self,
        _: &'a [String],
        _: &'a str,
    ) -> Answer<'a, Option<Vec<PartyId>>> {
        let found = vec![PERSON.parse().unwrap()];
        Box::pin(async { Some(found) })
    }
    fn delete_file<'a>(&'a self, _: &'a str) -> Answer<'a, bool> {
        Box::pin(async { false })
    }
}

/// The request of the sample with this name.
fn sample<O: Declared>(name: &str) -> Value {
    let request = suite::request::<O>(CASES, name);
    request
        .unwrap_or_else(|| panic!("no sample {name}"))
        .write()
}

/// The caller of the samples, with the key of the samples.
fn caller<O: Declared>(caller: Caller, approval: &[Approval]) -> Admitted<O> {
    let ask = Ask::new(O::OPERATION, caller).unwrap().showing(approval);
    Admitted::check(&ask.call().unwrap()).unwrap()
}

const STAFF: &[Approval] = &[Approval::Permission, Approval::Reason];
const TWO: &[Approval] = &[Approval::FourEyes, Approval::Reason];
const SESSION: &[Approval] = &[Approval::Session];
const NONE: &[Approval] = &[Approval::None];

/// The last byte of the ID in the samples, at the time that it says.
fn expect_id(world: &World, id: &str) -> Instant {
    let bytes = if id.starts_with("cns_") {
        ConsentId::parse(id).unwrap().to_bytes()
    } else {
        let digits = id.replace('-', "");
        u128::from_str_radix(&digits, 16).unwrap().to_be_bytes()
    };
    let mut millis = [0_u8; 8];
    millis[2..].copy_from_slice(&bytes[..6]);
    let millis = i64::from_be_bytes(millis);
    let before = world.clock.now();
    world.clock.set(Instant::from_unix_millis(millis).unwrap());
    world.next_id(bytes[15]);
    before
}

pub(crate) const PARTNER_RECORD: &str = "cns_01m8qedc00e008000000000001";
pub(crate) const TERMS_RECORD: &str = "cns_01m8qedc00e008000000000002";
const REQUEST: &str = "01900000-0000-7000-8000-000000000001";
const HOLD: &str = "01900000-0000-7000-8000-000000000002";
const RUN: &str = "01900000-0000-7000-8000-000000000003";
/// Found at the time of the samples, so that its ID is not older than the finding.
const INCIDENT: &str = "01a230e2-de38-7000-8000-000000000004";

async fn give(world: &World, id: &str, value: Value) {
    let before = expect_id(world, id);
    let approval = value["method"] == "CONSENT_METHOD_APPROVAL";
    let shown: &[Approval] = if approval {
        &[Approval::Approve]
    } else {
        SESSION
    };
    let ask = Ask::new(op::Give::OPERATION, Caller::Customer).unwrap();
    let admitted = world.by::<op::Give>(&ask.showing(shown));
    call!(world, give, op::Give, admitted, value).unwrap();
    world.clock.set(before);
}

async fn withdraw(world: &World) {
    let value = sample::<op::Withdraw>("a consent is withdrawn");
    let admitted = world.as_(Caller::Customer);
    call!(world, withdraw, op::Withdraw, admitted, value).unwrap();
}

async fn use_it(world: &World) {
    let value = sample::<op::ReportUse>("a use is recorded");
    let admitted = caller(Caller::System, NONE);
    call!(world, report_use, op::ReportUse, admitted, value).unwrap();
}

/// A request of this type, by the person (session) or by staff (identity checked).
async fn ask_for(world: &World, kind: &str, by: Caller) {
    let before = expect_id(world, REQUEST);
    let mut value = json!({"partyId": PERSON, "type": kind});
    let shown = if by == Caller::Staff {
        value["reasonCode"] = "letter".into();
        STAFF
    } else {
        SESSION
    };
    let ask = Ask::new(op::StartPrivacyRequest::OPERATION, by).unwrap();
    let admitted = world.by::<op::StartPrivacyRequest>(&ask.showing(shown));
    let made = call!(
        world,
        start_privacy_request,
        op::StartPrivacyRequest,
        admitted,
        value
    );
    made.unwrap();
    world.clock.set(before);
}

const COPY: &str = "CONSENT_REQUEST_TYPE_COPY";
const DELETION: &str = "CONSENT_REQUEST_TYPE_DELETION";

async fn run_copy(world: &World) {
    ask_for(world, COPY, Caller::Staff).await;
    let value = sample::<op::DecidePrivacyRequest>("staff run a request");
    let admitted = caller(Caller::Staff, STAFF);
    let ran = call!(
        world,
        decide_privacy_request,
        op::DecidePrivacyRequest,
        admitted,
        value
    );
    ran.unwrap();
}

async fn place(world: &World) {
    let before = expect_id(world, HOLD);
    let value = sample::<op::PlaceHold>("a hold is placed");
    let admitted = caller(Caller::Staff, STAFF);
    call!(world, place_hold, op::PlaceHold, admitted, value).unwrap();
    world.clock.set(before);
}

async fn incident(world: &World) {
    let before = expect_id(world, INCIDENT);
    let value = sample::<op::RecordIncident>("an incident is recorded");
    let admitted = caller(Caller::Staff, STAFF);
    let made = call!(world, record_incident, op::RecordIncident, admitted, value);
    made.unwrap();
    world.clock.set(before);
}

async fn assess(world: &World) {
    incident(world).await;
    let value = sample::<op::UpdateIncident>("an incident is assessed");
    let admitted = caller(Caller::Staff, STAFF);
    let done = call!(world, update_incident, op::UpdateIncident, admitted, value);
    done.unwrap();
}

async fn finished_run(world: &World) {
    let store = Store::new(world);
    for id in ["a", "b"] {
        store.put("messages", id, &[PERSON], 31);
    }
    let before = expect_id(world, RUN);
    retain(world, &store).await;
    world.clock.set(before);
}

async fn records(world: &World, given: &str) {
    let shared = sample::<op::Give>("a partner consent is given");
    match given {
        "the terms are accepted" => {
            let value = json!({"partyId": PERSON, "purpose": "CONSENT_PURPOSE_TERMS",
                "textId": "terms", "textVersion": "4", "language": "en",
                "method": "CONSENT_METHOD_TICK", "proofRef": "screen-2", "scope": ["use"]});
            give(world, TERMS_RECORD, value).await;
        }
        "the approval is used already" => {
            let mut other = partner(PERSON, &["balance"]);
            other["receiver"] = "ptn_01m8qedc00e008000000000002".into();
            other["method"] = "CONSENT_METHOD_APPROVAL".into();
            give(world, TERMS_RECORD, other).await;
        }
        _ => give(world, PARTNER_RECORD, shared).await,
    }
    match given {
        "the consent is withdrawn" => withdraw(world).await,
        "the use is recorded" => use_it(world).await,
        _ => {}
    }
}

async fn requests(world: &World, given: &str) {
    match given {
        "the identity of the requester is confirmed" => ask_for(world, COPY, Caller::Staff).await,
        "the request is running" => run_copy(world).await,
        "the part is delivered" => {
            run_copy(world).await;
            let value = sample::<op::SubmitPart>("a part is delivered");
            let ask = Ask::new(op::SubmitPart::OPERATION, Caller::System).unwrap();
            let ask = ask.from_module(kit_contract::Module::Messages);
            let admitted = Admitted::<op::SubmitPart>::check(&ask.call().unwrap()).unwrap();
            call!(world, submit_part, op::SubmitPart, admitted, value).unwrap();
        }
        "a deletion is asked and a hold is active" => {
            ask_for(world, DELETION, Caller::Staff).await;
            place(world).await;
        }
        "a deletion is asked and only one staff person has signed" => {
            ask_for(world, DELETION, Caller::Staff).await;
        }
        _ => ask_for(world, COPY, Caller::Customer).await,
    }
    let change = match given {
        "the request is finished" => "state = 'finished'",
        "the copy file has expired" => {
            "state = 'finished', file_ref = 'file-1', \
             file_expires_at = now() - interval '1 day'"
        }
        _ => "",
    };
    if !change.is_empty() {
        world.by_the_owner("request", &format!("UPDATE consent.request SET {change}"));
    }
    if given == "the request is withdrawn" {
        let value = sample::<op::CancelPrivacyRequest>("a request is withdrawn");
        let admitted = caller(Caller::Customer, SESSION);
        let done = call!(
            world,
            cancel_privacy_request,
            op::CancelPrivacyRequest,
            admitted,
            value
        );
        done.unwrap();
    }
}

async fn closing(world: &World) {
    let value = sample::<op::ConfirmClosed>("the relationship is closed");
    let admitted = caller(Caller::System, NONE);
    call!(world, confirm_closed, op::ConfirmClosed, admitted, value).unwrap();
}

/// The world of one sample. The retention rules are in force in every one.
pub(crate) async fn situation(given: &str) -> World {
    let world = World::new().await;
    assert!(publish(&world, rules()).await);
    let facts = &world.facts;
    facts.asks_messages.store(true, Ordering::SeqCst);
    match given {
        "" | "no deletion is asked" | "the person is signed in but has not approved" => {}
        "the party is below the majority age" => facts.young.store(true, Ordering::SeqCst),
        "the identity check of the person has failed" => {
            facts.unchecked.store(true, Ordering::SeqCst);
        }
        "the consent is given"
        | "the consent is withdrawn"
        | "the use is recorded"
        | "the terms are accepted"
        | "the approval is used already" => records(&world, given).await,
        "a copy request is open"
        | "the request is withdrawn"
        | "the request is finished"
        | "the copy file has expired"
        | "the identity of the requester is confirmed"
        | "the request is running"
        | "the part is delivered"
        | "a deletion is asked and a hold is active"
        | "a deletion is asked and only one staff person has signed" => {
            requests(&world, given).await;
        }
        "the closing is reported" => closing(&world).await,
        "a hold is active"
        | "the hold is placed with the same key"
        | "only one staff person has signed" => place(&world).await,
        "the hold is lifted" => {
            place(&world).await;
            let value = sample::<op::LiftHold>("a hold is lifted");
            let admitted = caller(Caller::Staff, TWO);
            call!(world, lift_hold, op::LiftHold, admitted, value).unwrap();
        }
        "one run has finished" => finished_run(&world).await,
        "an incident is open" | "the incident is recorded with the same key" => {
            incident(&world).await;
        }
        "the incident is assessed with the same key" => assess(&world).await,
        "an incident is assessed" => {
            assess(&world).await;
            jobs_at(&world, Duration::from_secs(1), Arc::new(Finds)).await;
        }
        other => panic!("no situation {other}"),
    }
    world
}
