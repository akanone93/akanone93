// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The register, marketing, minors and incidents (CNS-070 to 085).

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use consent::{ConsentApi, ConsentError, op};
use kit_contract::testing::PERSON;
use kit_contract::{Approval, Caller, Country};
use kit_ids::{Clock, Instant};
use serde_json::{Value, json};

use crate::later::jobs_at;
use crate::world::{MINOR, Silent, World, call, code, request};

fn now(world: &World) -> String {
    world.clock.now().to_string()
}

fn marketing(party: &str, group: &str) -> Value {
    json!({"partyId": party, "purpose": "CONSENT_PURPOSE_MARKETING", "textId": "marketing",
        "textVersion": "4", "language": "en", "method": "CONSENT_METHOD_TICK",
        "proofRef": "screen-1", "scope": [group]})
}

async fn record(world: &World, class: &str) -> (String, String) {
    let admitted = world.staff::<op::RecordIncident>(&[Approval::Permission, Approval::Reason]);
    let value = json!({"foundAt": now(world), "categories": ["messages"],
        "description": "a file was open", "reasonCode": "reported", "incidentClass": class});
    let made = call!(world, record_incident, op::RecordIncident, admitted, value);
    let made = made.unwrap().incident;
    (made.id.as_str().to_owned(), made.etag.as_str().to_owned())
}

async fn update(world: &World, value: Value) -> (String, String) {
    let admitted = world.staff::<op::UpdateIncident>(&[Approval::Permission, Approval::Reason]);
    let done = call!(world, update_incident, op::UpdateIncident, admitted, value);
    let etag = done.as_ref().map(|a| a.incident.etag.as_str().to_owned());
    (code(&done), etag.unwrap_or_default())
}

fn change(id: &str, etag: &str, state: &str) -> Value {
    json!({"incidentId": id, "etag": etag, "reasonCode": "work",
        "state": format!("CONSENT_INCIDENT_STATE_{state}"), "personsCount": "2",
        "measures": "file closed"})
}

#[tokio::test]
async fn the_register_names_every_personal_field_and_where_data_may_go() {
    let world = World::new().await;
    let admitted = world.staff::<op::GetRegister>(&[Approval::Permission]);
    assert!(crate::retention::publish(&world, crate::retention::rules()).await);
    let mut seen = Vec::new();
    let mut token: Option<String> = None;
    loop {
        let mut value = json!({"pageSize": 100});
        if let Some(token) = &token {
            value["pageToken"] = token.clone().into();
        }
        let page = world
            .module
            .get_register(
                &mut world.context(),
                &admitted,
                request::<op::GetRegister>(value),
            )
            .await
            .unwrap();
        seen.extend(page.entries);
        token = page.next_page_token.map(|t| t.as_str().to_owned());
        if token.is_none() {
            break;
        }
    }
    // Verifies: CNS-070. Verifies: CNS-071.
    assert_eq!(seen.len(), 348);
    let entry = seen
        .iter()
        .find(|e| e.source.as_str() == "consent.consent_service_place_hold_request.reason")
        .unwrap();
    assert!(entry.period.is_some() && !entry.locations.is_empty());
    assert!(seen.iter().any(|e| e.source.as_str() == "connector.bureau"));
    // Verifies: CNS-072.
    let country = |c: &str| Country::parse(c).unwrap();
    assert!(world.module.allows_locations(&[country("ET")]).is_ok());
    for declared in [vec![country("ET"), country("KE")], Vec::new()] {
        assert!(matches!(
            world.module.allows_locations(&declared),
            Err(ConsentError::LocationNotAllowed)
        ));
    }
}

#[tokio::test]
async fn marketing_is_agreed_to_one_channel_group_at_a_time() {
    let world = World::new().await;
    let mut both = marketing(PERSON, "sms");
    both["scope"] = json!(["sms", "email"]);
    let refused = call!(world, give, op::Give, world.as_(Caller::Customer), both);
    assert!(code(&refused).contains("WLT-0002"));
    // Verifies: CNS-083.
    assert!(!world.check(PERSON, "MARKETING", None, "sms").await);
    let sms = marketing(PERSON, "sms");
    let sms = call!(world, give, op::Give, world.as_(Caller::Customer), sms).unwrap();
    let email = marketing(PERSON, "email");
    call!(world, give, op::Give, world.as_(Caller::Customer), email).unwrap();
    assert!(world.check(PERSON, "MARKETING", None, "sms").await);
    assert!(world.check(PERSON, "MARKETING", None, "email").await);
    assert!(!world.check(PERSON, "MARKETING", None, "push").await);
    // Verifies: CNS-084.
    // Example: CNS-084/a.
    let value = json!({"recordId": sms.record.id.to_string()});
    let gone = call!(
        world,
        withdraw,
        op::Withdraw,
        world.as_(Caller::Customer),
        value
    );
    assert_eq!(code(&gone), "");
    assert!(!world.check(PERSON, "MARKETING", None, "sms").await);
    assert!(world.check(PERSON, "MARKETING", None, "email").await);
}

#[tokio::test]
async fn what_a_guardian_agreed_to_ends_after_the_grace_of_majority() {
    let world = World::new().await;
    // Verifies: CNS-073.
    // Example: CNS-073/a.
    let alone = marketing(MINOR, "sms");
    let admitted = world.as_::<op::Give>(Caller::System);
    let refused = call!(world, give, op::Give, admitted, alone.clone());
    assert!(code(&refused).contains("GUARDIAN"), "{}", code(&refused));
    call!(world, give, op::Give, world.as_(Caller::Customer), alone).unwrap();
    let sweep = async || {
        let mut context = world.context();
        world.module.sweep(&mut context, &Silent).await.unwrap();
    };
    sweep().await;
    // Nothing ends while the party is a minor.
    let end = "SELECT coalesce((expires_at < now() + interval '31 days')::text, 'none') \
               FROM consent.record";
    assert_eq!(world.db.ask(end), "none");
    // Verifies: CNS-074.
    world.facts.grown.store(true, Ordering::SeqCst);
    sweep().await;
    assert_eq!(world.db.ask(end), "true");
    assert!(world.check(MINOR, "MARKETING", None, "sms").await);
    assert!(world.refuses("UPDATE consent.record SET expires_at = expires_at + interval '1 day'"));
}

#[tokio::test]
async fn an_incident_opens_every_notice_and_alerts_until_it_is_recorded() {
    let world = World::new().await;
    let (id, _) = record(&world, "I1").await;
    // Verifies: CNS-080. Verifies: CNS-085.
    // Example: CNS-085/a.
    assert_eq!(
        world.db.ask(
            "SELECT string_agg(receiver || ':' || CASE WHEN without_delay THEN 'now' ELSE \
             extract(epoch FROM s.due_at - i.found_at)::bigint::text END, ',' ORDER BY receiver) \
             FROM consent.incident_step AS s JOIN consent.incident AS i ON i.id = s.incident_id \
             WHERE receiver <> 'bank'"
        ),
        "persons:now,regulator:259200,supervisor:14400"
    );
    assert_eq!(
        world.db.ask(
            "SELECT (s.due_at = i.found_at + interval '1 month')::text FROM consent.incident_step \
             AS s JOIN consent.incident AS i ON i.id = s.incident_id WHERE receiver = 'bank'"
        ),
        "true"
    );
    // Verifies: CNS-081.
    // Example: CNS-081/a.
    let due = "SELECT count(*) FROM consent.kit_jobs WHERE name = 'consent.StaffAlert' \
               AND key LIKE '%:authority:%'";
    let outside = Arc::new(Silent);
    jobs_at(&world, Duration::from_hours(35), outside.clone()).await;
    assert_eq!(world.db.ask(due), "0");
    jobs_at(&world, Duration::from_hours(37), outside.clone()).await;
    assert_eq!(world.db.ask(due), "1");
    jobs_at(&world, Duration::from_hours(73), outside).await;
    assert_eq!(world.db.ask(due), "2");
    assert!(world.refuses(&format!(
        "UPDATE consent.incident SET authority_deadline_at = now() + interval '1 year' \
         WHERE id = '{id}'"
    )));
}

#[tokio::test]
async fn an_incident_closes_only_when_every_notice_has_gone() {
    let world = World::new().await;
    let (id, etag) = record(&world, "I1").await;
    let (refused, _) = update(&world, change(&id, &etag, "CLOSED")).await;
    assert!(refused.contains("ILLEGAL_STATE_CHANGE"), "{refused}");
    let (done, etag) = update(&world, change(&id, &etag, "ASSESSED")).await;
    assert_eq!(done, "");
    let (stale, _) = update(&world, change(&id, "1", "ASSESSED")).await;
    assert!(stale.contains("WLT-"), "{stale}");
    let mut closing = change(&id, &etag, "CLOSED");
    closing["noNoticeReason"] = "no data left".into();
    let (open, _) = update(&world, closing.clone()).await;
    assert!(open.contains("ILLEGAL_STATE_CHANGE"), "{open}");
    assert!(world.refuses("UPDATE consent.incident SET state = 'closed', no_notice_reason = 'x'"));

    // Verifies: CNS-082.
    let admitted = world.staff::<op::ListAffected>(&[Approval::Permission, Approval::Reason]);
    let value = json!({"incidentId": id, "reasonCode": "notice", "pageSize": 1});
    let listed = async || {
        world
            .module
            .list_affected(
                &mut world.context(),
                &admitted,
                request::<op::ListAffected>(value.clone()),
            )
            .await
    };
    // Not yet found is not the same as nobody.
    assert!(code(&listed().await).contains("WLT-"));
    jobs_at(&world, Duration::from_secs(1), Arc::new(Silent)).await;
    let first = listed().await.unwrap();
    assert_eq!(first.party_ids.len(), 1);
    assert!(first.next_page_token.is_some());
    assert_eq!(
        world.db.ask("SELECT persons_count FROM consent.incident"),
        "2"
    );
    assert_eq!(
        world
            .db
            .ask("SELECT position('pty_'::bytea IN parties) FROM consent.affected"),
        "0"
    );

    let now_at = now(&world);
    closing["sent"] = ["supervisor", "regulator", "bank", "persons"]
        .map(|r| json!({"receiver": r, "form": "first", "sentAt": now_at, "receipt": "r-1"}))
        .into_iter()
        .collect();
    let (closed, _) = update(&world, closing).await;
    assert_eq!(closed, "");
    assert!(world.refuses("UPDATE consent.incident SET state = 'open'"));
    assert!(world.refuses("UPDATE consent.incident_step SET sent_at = now()"));
    let admitted = world.staff::<op::ListIncidents>(&[Approval::Permission]);
    let filter = request::<op::ListIncidents>(json!({"state": "CONSENT_INCIDENT_STATE_CLOSED"}));
    let listed = world
        .module
        .list_incidents(&mut world.context(), &admitted, filter)
        .await
        .unwrap();
    assert_eq!(listed.incidents[0].steps.len(), 4);
}

#[tokio::test]
async fn an_incident_names_everybody_who_must_be_told_and_alerts_its_leader() {
    let world = World::new().await;
    let named = "SELECT string_agg(receiver || ':' || extract(epoch FROM r.due_at - \
                 i.found_at)::bigint, ',' ORDER BY receiver) FROM consent.incident_receiver AS r \
                 JOIN consent.incident AS i ON i.id = r.incident_id WHERE i.class = ";
    // Verifies: SCR-133. Nobody has said whom it concerns: everybody.
    let (id, etag) = record(&world, "I2").await;
    assert_eq!(
        world.db.ask(&format!("{named}'I2'")),
        "data_protection_authority:259200,fraud_office:0,networks:0,persons_concerned:259200,\
         platform_and_institutions:3600,supervisor:0"
    );
    assert_eq!(
        world
            .db
            .ask("SELECT count(DISTINCT leader) FROM consent.incident"),
        "1"
    );
    let alerts = "SELECT count(*) FROM consent.kit_jobs WHERE name = 'consent.StaffAlert' \
                  AND key LIKE '%:receiver:platform%' AND convert_from(content, 'UTF8') LIKE '% stf_%'";
    let outside = Arc::new(Silent);
    jobs_at(&world, Duration::from_mins(29), outside.clone()).await;
    assert_eq!(world.db.ask(alerts), "0");
    // At half, at the end, and every hour until the notice is recorded.
    for (minutes, count) in [(31, "1"), (61, "2"), (122, "3")] {
        jobs_at(&world, Duration::from_mins(minutes), outside.clone()).await;
        assert_eq!(world.db.ask(alerts), count, "after {minutes} minutes");
    }
    let mut told = change(&id, &etag, "OPEN");
    told["sent"] = json!([{"receiver": "platform_and_institutions", "form": "notice",
        "sentAt": now(&world), "receipt": "r-1"}]);
    let (done, etag) = update(&world, told.clone()).await;
    assert_eq!(done, "");
    jobs_at(&world, Duration::from_hours(9), outside).await;
    assert_eq!(world.db.ask(alerts), "3");
    // A receiver nobody knows, and a duty that somebody wants to take away.
    told["etag"] = etag.into();
    told["sent"][0]["receiver"] = "a_friend".into();
    assert!(update(&world, told).await.0.contains("WLT-0002"));
    for change in [
        "UPDATE consent.incident_receiver SET due_at = now() + interval '1 year'",
        "UPDATE consent.incident_receiver SET told_at = NULL, receipt = NULL",
        "DELETE FROM consent.incident_receiver",
    ] {
        assert!(world.refuses(change), "{change}");
    }
}

#[tokio::test]
async fn staff_are_told_before_a_permit_ends_and_when_it_has() {
    let world = World::new().await;
    let end = 1_804_000_000_000_i64;
    let day = 86_400_000_i64;
    let told = "SELECT count(*) FROM consent.kit_jobs WHERE key LIKE 'permit_%'";
    for (before, expected) in [(91, "0"), (90, "1"), (30, "2"), (30, "2"), (0, "3")] {
        let at = end.saturating_sub(day.saturating_mul(before));
        world.clock.set(Instant::from_unix_millis(at).unwrap());
        let mut context = world.context();
        world.module.sweep(&mut context, &Silent).await.unwrap();
        assert_eq!(world.db.ask(told), expected, "{before} days");
    }
}
