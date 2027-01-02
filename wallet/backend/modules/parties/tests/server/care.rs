// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The mark that more care is needed: who sets it, who reads it, and that nobody else does.

use core::fmt::Write as _;

use kit_contract::{Admitted, Caller, Code, Module, Value};
use parties::keys::KeyKind;
use parties::{PartyApi, Settings, op};

use crate::reading::{as_module, by_hand, json, read};
use crate::world::{World, admitted, local, text, write};

const ME: &str = "pty_01jv000000e00800000000000a";

async fn world() -> World {
    let codes = |all: &[&str]| all.iter().map(|c| Code::parse(c).unwrap()).collect();
    let settings = Settings {
        care_needs: codes(&["more_time", "read_aloud"]),
        care_contacts: codes(&["call", "branch"]),
        care_max_days: 30,
        ..Settings::default()
    };
    let world = World::with(settings, None, 10_000).await;
    // The person of the samples, with keys of its own.
    let keys = local(&[1], &world.clock, &world.random, 10);
    let party = kit_ids::PartyId::parse(ME).unwrap();
    let (_, contact) = keys.create(party, KeyKind::Contact).await.unwrap();
    let (_, protected) = keys.create(party, KeyKind::Protected).await.unwrap();
    let hex = |bytes: &[u8]| {
        bytes.iter().fold(String::new(), |mut all, byte| {
            all.write_fmt(format_args!("{byte:02x}")).unwrap();
            all
        })
    };
    let insert = format!(
        "INSERT INTO party.party (id, kind, state, level, contact_key, protected_key,
             key_version, cause_id)
         VALUES ('{}', 'person', 'prospect', 'level0', '\\x{}', '\\x{}', 1, kit.current_cause())",
        uuid(ME),
        hex(&contact),
        hex(&protected)
    );
    by_hand(&world, None, &insert).unwrap();
    world
}

fn uuid(party: &str) -> String {
    let id = kit_ids::PartyId::parse(party).unwrap();
    format!("{:032x}", u128::from_be_bytes(id.to_bytes()))
}

fn day(world: &World, ahead: i64) -> String {
    let days = format!(
        "SELECT ((timestamptz '{}')::date + {ahead})::text",
        kit_ids::Clock::now(&*world.clock)
    );
    world.sql(&days)
}

fn mark(party: &str, need: &str, ends: &str, evidence: &str) -> Value {
    json(&format!(
        r#"{{"partyId":"{party}","need":"{need}","contact":"call","endsOn":"{ends}",
        "evidence":[{evidence}]}}"#
    ))
}

fn me<O: kit_contract::Declared>() -> Admitted<O> {
    admitted(Caller::Customer, Module::Identity, None).unwrap()
}

fn staff<O: kit_contract::Declared>() -> Admitted<O> {
    let shown = [kit_contract::Approval::Reason];
    admitted(Caller::Staff, Module::Staff, Some(&shown)).unwrap()
}

fn ask(purpose: &str) -> Value {
    json(&format!(r#"{{"partyId":"{ME}","purpose":"{purpose}"}}"#))
}

fn module(module: Module) -> Admitted<op::GetCare> {
    admitted(Caller::System, module, None).unwrap()
}

// Verifies: PTY-109.
#[tokio::test(flavor = "multi_thread")]
async fn a_person_states_sees_and_removes_that_more_care_is_needed() {
    let world = world().await;
    let ends = day(&world, 30);
    let alone = json(&format!(r#"{{"partyId":"{ME}"}}"#));
    let none = read!(world, get_care, me(), alone.clone()).unwrap();
    assert_eq!(none.care, None);
    for (body, field) in [
        (mark(ME, "illness", &ends, ""), "need"),
        (mark(ME, "more_time", &day(&world, 31), ""), "ends_on"),
        (mark(ME, "more_time", &day(&world, -1), ""), "ends_on"),
        (mark(ME, "more_time", "2026-02-30", ""), "ends_on"),
        (mark(ME, "more_time", &ends, "\"note\""), "evidence"),
    ] {
        let refused = write!(world, set_care, me::<op::SetCare>(), body).unwrap_err();
        assert!(refused.contains("WLT-1301"), "{field}: {refused}");
    }
    let made = write!(
        world,
        set_care,
        me::<op::SetCare>(),
        mark(ME, "more_time", &ends, "")
    );
    assert!(!made.unwrap().care.by_staff);
    let twice = mark(ME, "read_aloud", &day(&world, 0), "");
    write!(world, set_care, me::<op::SetCare>(), twice).unwrap();
    let seen = read!(world, get_care, me(), alone.clone())
        .unwrap()
        .care
        .unwrap();
    assert_eq!(
        (seen.need.as_str(), seen.contact.as_str()),
        ("read_aloud", "call")
    );
    assert_eq!(text(&seen.ends_on), day(&world, 0));
    // The database holds no readable word of it, and the person needs nobody to remove it.
    let words = "SELECT count(*) FROM party.care WHERE encode(sealed, 'escape') ~ 'read|call'";
    assert_eq!(world.sql(words), "0");
    for _ in 0..2 {
        write!(world, end_care, me::<op::EndCare>(), alone.clone()).unwrap();
    }
    assert_eq!(read!(world, get_care, me(), alone).unwrap().care, None);
    assert_eq!(world.sql("SELECT count(*) FROM party.care"), "0");
}

// Verifies: PTY-109.
#[tokio::test(flavor = "multi_thread")]
async fn staff_enter_the_mark_only_with_the_consent_of_the_person() {
    let world = world().await;
    let ends = day(&world, 5);
    let without = mark(ME, "more_time", &ends, "");
    let refused = write!(world, set_care, staff::<op::SetCare>(), without).unwrap_err();
    assert!(refused.contains("WLT-1319"), "{refused}");
    let with = mark(ME, "more_time", &ends, "\"file 7\"");
    let made = write!(world, set_care, staff::<op::SetCare>(), with).unwrap();
    assert!(made.care.by_staff);
    let forced = format!(
        "UPDATE party.care SET evidence = NULL WHERE party_id = '{}'",
        uuid(ME)
    );
    assert!(by_hand(&world, None, &forced).is_err());
    assert!(as_module(&world, "DELETE FROM party.care").is_err());
    // A mark that ended is not told, even before it is deleted.
    let ended = "ALTER TABLE party.care DROP CONSTRAINT care_ends;
         UPDATE party.care SET ends_on = '2000-01-01'";
    by_hand(&world, None, ended).unwrap();
    let seen = read!(world, get_care, module(Module::Trust), ask("more_care")).unwrap();
    assert_eq!(seen.care, None);
    world.parties.upkeep(&mut world.context()).await.unwrap();
    assert_eq!(world.sql("SELECT count(*) FROM party.care"), "0");
}

// Verifies: PTY-109, PTY-110.
#[tokio::test(flavor = "multi_thread")]
async fn only_support_and_trust_read_the_mark_and_only_for_this_purpose() {
    let world = world().await;
    let body = mark(ME, "more_time", &day(&world, 5), "");
    write!(world, set_care, me::<op::SetCare>(), body).unwrap();
    for reader in [Module::Support, Module::Trust] {
        let seen = read!(world, get_care, module(reader), ask("more_care")).unwrap();
        assert_eq!(seen.care.unwrap().need.as_str(), "more_time");
        let other = read!(world, get_care, module(reader), ask("support_case")).unwrap_err();
        assert!(other.contains("WLT-1312"), "{other}");
    }
    let read_twice = "SELECT count(*) FROM party.reading WHERE operation = 'party.GetCare'";
    assert_eq!(world.sql(read_twice), "2");
    for other in [
        Module::Lending,
        Module::PricingLimits,
        Module::Insights,
        Module::Reporting,
        Module::Marketplace,
        Module::Risk,
    ] {
        // The interface lets none of them in, whatever purpose they give.
        let asked = admitted::<op::GetCare>(Caller::System, other, None);
        assert!(asked.is_none(), "{other:?}");
    }
    let alerts = "SELECT count(*) FROM party.alert WHERE kind = 'field_not_permitted'";
    assert_ne!(world.sql(alerts), "0");
    // Somebody else's mark is not found, whoever the customer is.
    let other = world
        .person("Almaz", "Tadesse", "1991-04-02")
        .await
        .unwrap();
    let theirs = json(&format!(r#"{{"partyId":"{other}"}}"#));
    let refused = read!(world, get_care, me(), theirs.clone()).unwrap_err();
    assert!(refused.contains("WLT-1300"), "{refused}");
    let refused = write!(world, end_care, me::<op::EndCare>(), theirs).unwrap_err();
    assert!(refused.contains("WLT-1300"), "{refused}");
}

// Verifies: PTY-110.
#[tokio::test(flavor = "multi_thread")]
async fn staff_without_the_duty_do_not_read_the_mark_and_no_record_carries_it() {
    let world = world().await;
    let body = mark(ME, "more_time", &day(&world, 5), "");
    write!(world, set_care, me::<op::SetCare>(), body).unwrap();
    // Staff read only through support and trust, which ask for the duty; never by themselves.
    let staff = admitted::<op::GetCare>(Caller::Staff, Module::Parties, None);
    assert!(staff.is_none());
    read!(world, get_care, module(Module::Support), ask("more_care")).unwrap();
    // No table of the module other than the sealed mark holds what the mark says.
    let found = "SELECT coalesce(string_agg(t.table_name, ','), '') FROM information_schema.tables
        AS t WHERE t.table_schema = 'party' AND t.table_type = 'BASE TABLE'
        AND query_to_xml(format('SELECT * FROM party.%I', t.table_name), false, true, '')::text
            ~ 'more_time'";
    assert_eq!(world.sql(found), "");
}
