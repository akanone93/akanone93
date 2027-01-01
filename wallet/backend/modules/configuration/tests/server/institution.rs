// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The institution, maintenance notices and the calendar.

use std::sync::Arc;

use configuration::institution::{Reports, Setup};
use configuration::values::Pack;
use configuration::{
    AnnounceMaintenanceRequest, ConfigApi, ConfigInstitutionState as State, Configuration,
    EndMaintenanceRequest, GetCapabilitiesRequest, GetInstitutionRequest, Reader,
    SetInstitutionStatusRequest, op,
};
use kit_contract::testing::Ask;
use kit_contract::{Admitted, Approval, Caller, Code, Declared, PersonalText};
use kit_db::Cause;

use crate::{Failed, World, admitted, serving, serving_with};

/// Every reported item is passed; whether something is left is as given.
struct Passed(Option<bool>);

impl Reports for Passed {
    fn item(&self, _: &str) -> Option<bool> {
        Some(true)
    }
    fn nothing_left(&self) -> Option<bool> {
        self.0
    }
}

fn setup(code: &str) -> Setup {
    Setup {
        code: code.to_owned(),
        legal_name: "A".to_owned(),
        country: "ET".to_owned(),
        organisation_ref: "org".to_owned(),
    }
}

async fn status(
    world: &mut World,
    module: &Configuration,
    to: State,
    shown: &[Approval],
) -> String {
    let etag = world.db.ask("SELECT 'v' || etag FROM config.institution");
    let request = SetInstitutionStatusRequest {
        state: to,
        etag: kit_contract::Token::parse(&etag).unwrap(),
        closing_date: Some(kit_ids::CalendarDate::parse("2027-06-01").unwrap()),
        reason: PersonalText::new("why".to_owned()),
    };
    let ask = Ask::new(op::SetInstitutionStatus::OPERATION, Caller::Staff)
        .unwrap()
        .showing(shown);
    let allowed = Admitted::<op::SetInstitutionStatus>::check(&ask.call().unwrap());
    let Ok(allowed) = allowed else {
        return "not admitted".to_owned();
    };
    match module
        .set_institution_status(&mut world.ctx, &allowed, request)
        .await
    {
        Ok(answer) => format!("Ok {:?}", answer.institution.state),
        Err(refused) => format!("{refused:?}"),
    }
}

// Verifies: CFG-091, CFG-092, CFG-093, CFG-094, CFG-095.
// Example: CFG-092/a, CFG-094/a.
#[tokio::test(flavor = "multi_thread")]
async fn the_states_move_only_as_drawn_and_live_needs_every_item() {
    let (mut world, reader, module) = serving().await;
    module
        .set_up(&mut world.ctx, &setup("bank-a"))
        .await
        .unwrap();
    module
        .set_up(&mut world.ctx, &setup("bank-a"))
        .await
        .unwrap();
    let other = module.set_up(&mut world.ctx, &setup("bank-b")).await;
    assert!(
        format!("{other:?}").contains("INSTITUTION_EXISTS"),
        "{other:?}"
    );
    let two = [Approval::FourEyes, Approval::Reason];
    let jump = status(&mut world, &module, State::Live, &two).await;
    assert!(jump.contains("INSTITUTION_STATE"), "{jump}");
    let one = status(
        &mut world,
        &module,
        State::Configuring,
        &[Approval::Permission],
    )
    .await;
    assert_eq!(one, "not admitted");
    assert_eq!(
        status(&mut world, &module, State::Configuring, &two).await,
        "Ok Configuring"
    );
    let done = module.set_up(&mut world.ctx, &setup("bank-a")).await;
    assert!(done.is_err(), "the set-up has ended");
    let early = status(&mut world, &module, State::Testing, &two).await;
    assert!(
        early.contains("INSTITUTION_STATE"),
        "no pack is chosen: {early}"
    );
    // By hand the database holds the same rules.
    world
        .run(true, "UPDATE config.institution SET state = 'live'")
        .unwrap_err();
    world
        .run(true, "UPDATE config.institution SET state = 'testing'")
        .unwrap();
    let open = status(&mut world, &module, State::Live, &two).await;
    assert!(open.contains("CHECKLIST_INCOMPLETE"), "{open}");
    world
        .run(
            true,
            "UPDATE config.institution SET state = 'live', changed_by = 'a', second_by = 'b'",
        )
        .unwrap();
    assert!(
        reader.allows("add_money").is_err(),
        "not read yet: nothing but viewing"
    );
    assert_eq!(
        status(&mut world, &module, State::Suspended, &two).await,
        "Ok Suspended"
    );
    reader.refresh(&mut world.ctx).await.unwrap();
    assert!(reader.allows("add_money").is_err());
    assert!(reader.allows("withdraw").is_ok());
    assert_eq!(
        status(&mut world, &module, State::Closing, &two).await,
        "Ok Closing"
    );
    reader.refresh(&mut world.ctx).await.unwrap();
    let sending = reader.allows("send");
    assert!(
        matches!(sending, Err(configuration::ConfigError::FunctionSuspended)),
        "{sending:?}"
    );
    assert!(reader.allows("view").is_ok());
    let left = status(&mut world, &module, State::Closed, &two).await;
    assert!(left.contains("INSTITUTION_STATE"), "{left}");
    let empty = module.with_reports(Arc::new(Passed(Some(true))));
    assert_eq!(
        status(&mut world, &empty, State::Closed, &two).await,
        "Ok Closed"
    );
    let request = GetInstitutionRequest {};
    let ask = Ask::new(op::GetInstitution::OPERATION, Caller::Staff).unwrap();
    let allowed = Admitted::check(&ask.call().unwrap()).unwrap();
    let all = empty
        .get_institution(&mut world.ctx, &allowed, request)
        .await
        .unwrap();
    assert_eq!(all.institution.checklist.len(), 10);
}

// Verifies: CFG-114.
#[tokio::test(flavor = "multi_thread")]
async fn no_institution_goes_live_with_a_law_that_no_program_reads() {
    let base = include_bytes!("../../../../../countries/xb/pack.json");
    let own = include_bytes!("../../../../../countries/xu/pack.json");
    let pack = || Pack::load(own, Some(base)).unwrap();
    let today = "2027-01-01";
    let idle = include_str!("../../../../../registers/readers/idle.txt").lines();
    let law = idle
        .filter(|key| !key.starts_with('#'))
        .find(|key| pack().on(key, today).is_some())
        .unwrap();
    let (mut world, _, module) = serving_with("test", pack()).await;
    module
        .set_up(&mut world.ctx, &setup("bank-a"))
        .await
        .unwrap();
    for state in ["configuring", "testing"] {
        let change = format!("UPDATE config.institution SET state = '{state}'");
        world.run(true, &change).unwrap();
    }
    // Everything that others report is passed, so that only the pack is left.
    let module = module.with_reports(Arc::new(Passed(Some(true))));
    let two = [Approval::FourEyes, Approval::Reason];
    let refused = status(&mut world, &module, State::Live, &two).await;
    assert!(refused.contains("CHECKLIST_INCOMPLETE"), "{refused}");
    let ask = Ask::new(op::GetInstitution::OPERATION, Caller::Staff).unwrap();
    let allowed = Admitted::check(&ask.call().unwrap()).unwrap();
    let shown = module
        .get_institution(&mut world.ctx, &allowed, GetInstitutionRequest {})
        .await
        .unwrap();
    let named = shown.institution.checklist.iter();
    let named = named.filter(|i| i.state == configuration::ConfigChecklistState::Failed);
    assert!(named.map(|i| i.item.as_str()).any(|i| i == law), "{law}");
    assert_eq!(
        world.db.ask("SELECT state FROM config.institution"),
        "testing"
    );
}

fn notice(keys: &[&str], from: &str, to: &str) -> AnnounceMaintenanceRequest {
    AnnounceMaintenanceRequest {
        services: vec![Code::parse("cards").unwrap()],
        starts_at: kit_ids::Instant::parse(from).unwrap(),
        ends_at: kit_ids::Instant::parse(to).unwrap(),
        text_keys: keys.iter().map(|k| Code::parse(k).unwrap()).collect(),
        reason: PersonalText::new("work".to_owned()),
    }
}

async fn announce(
    world: &mut World,
    module: &Configuration,
    request: AnnounceMaintenanceRequest,
) -> Result<String, String> {
    let allowed = admitted::<op::AnnounceMaintenance>();
    let done: Result<_, Failed> = world
        .ctx
        .transaction(Cause::operation("config.AnnounceMaintenance"), async |tx| {
            let answer = module.announce_maintenance(tx, &allowed, request.clone());
            answer.await.map_err(Failed::Refused)
        })
        .await;
    done.map(|a| a.notice.id.as_str().to_owned())
        .map_err(|e| format!("{e:?}"))
}

// Verifies: CFG-103, CFG-104, CFG-101, CFG-073, QLT-025.
// Example: CFG-101/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_notice_is_shown_stops_changes_while_it_runs_and_the_calendar_is_asked_for() {
    let (mut world, reader, module) = serving().await;
    let (from, to) = ("2026-01-01T00:00:00.000Z", "2099-01-01T00:00:00.000Z");
    for wrong in [notice(&["m.fr"], from, to), notice(&["m.en"], to, from)] {
        let refused = announce(&mut world, &module, wrong).await.unwrap_err();
        assert!(refused.contains("DOCUMENT_INVALID"), "{refused}");
    }
    let id = announce(&mut world, &module, notice(&["m.en"], from, to))
        .await
        .unwrap();
    reader.refresh(&mut world.ctx).await.unwrap();
    let now = crate::clock();
    let now = kit_ids::Clock::now(now.as_ref());
    assert!(reader.in_service("cards", now).is_err());
    assert!(reader.in_service("loans", now).is_ok());
    let allowed = kit_contract::testing::admitted::<op::GetCapabilities>(Caller::Customer).unwrap();
    let ask = |tag| GetCapabilitiesRequest {
        entity_tag: tag,
        app_version: None,
        party_id: None,
    };
    let first = module
        .get_capabilities(&mut world.ctx, &allowed, ask(None))
        .await
        .unwrap();
    assert_eq!(first.notices.len(), 1);
    let again = module
        .get_capabilities(&mut world.ctx, &allowed, ask(Some(first.entity_tag)))
        .await
        .unwrap();
    assert!(again.unchanged && again.notices.is_empty());
    let request = EndMaintenanceRequest {
        notice_id: Code::parse(&id).unwrap(),
        reason: PersonalText::new("done".to_owned()),
    };
    let ending = admitted::<op::EndMaintenance>();
    let done: Result<_, Failed> = world
        .ctx
        .transaction(Cause::operation("config.EndMaintenance"), async |tx| {
            let answer = module.end_maintenance(tx, &ending, request.clone());
            answer.await.map_err(Failed::Refused)
        })
        .await;
    done.unwrap();
    reader.refresh(&mut world.ctx).await.unwrap();
    assert!(reader.in_service("cards", now).is_ok());
    // The first of January 2026 is more than the warning time before 2027.
    assert!(!module.check_calendar(&mut world.ctx).await.unwrap());
    let late =
        kit_ids::FixedClock::new(kit_ids::Instant::parse("2026-11-02T00:00:00.000Z").unwrap());
    let reader = Arc::new(Reader::empty(
        crate::pack(),
        Arc::new(crate::Rules("")),
        crate::clock(),
        crate::staff::trust(),
    ));
    let november = Configuration::new(
        reader,
        Arc::new(late),
        Arc::new(kit_ids::SeededRandom::new(9)),
        crate::staff::Staff::new(),
    );
    assert!(november.check_calendar(&mut world.ctx).await.unwrap());
    assert!(
        !november.check_calendar(&mut world.ctx).await.unwrap(),
        "once a day"
    );
}

// Verifies: CFG-100, MOV-006 (I).
#[tokio::test(flavor = "multi_thread")]
async fn the_released_calendar_says_when_money_leaves_and_without_one_nothing_leaves() {
    let (mut world, _, module) = serving().await;
    let zone = r#"{"packVersion":"t.1","groups":{"calendar":[{"key":"calendar.timeZone","unit":"code","evidence":"defined","source":{"title":"t","section":"s"},"readOn":"2026-01-01","value":"Africa/Addis_Ababa","direction":"fixed"}]}}"#;
    let mut reader = Vec::new();
    // The country rests on a Friday that the released calendar does not name.
    let entry = r#""readOn":"2026-01-01","value":"Africa/Addis_Ababa","direction":"fixed"}]"#;
    let friday = r#","holidays":[{"key":"holidays.list","unit":"list","evidence":"defined","source":{"title":"t","section":"s"},"readOn":"2026-01-01","value":["2026-03-13"],"direction":"set"}]"#;
    let resting = zone.replace(entry, &format!("{entry}{friday}"));
    // It names its zone by a rule, as a country may that no list of zones knows.
    let resting = resting.replace("Africa/Addis_Ababa", "<+03>-3");
    let packs = [zone, &resting].map(|text| Pack::read(text.as_bytes()).unwrap());
    let [plain, resting] = packs;
    for pack in [crate::pack(), plain, resting] {
        let rules = Arc::new(crate::Rules("broken"));
        let trust = crate::staff::trust_with("test", std::time::Duration::ZERO);
        let ctx = &mut world.ctx;
        let started = Reader::start(ctx, pack, rules, crate::clock(), trust).await;
        reader.push(started.unwrap());
    }
    let currency = kit_money::Currency::parse("ETB").unwrap();
    let day = |reader: &Reader, network: &str, now: &str| {
        let now = kit_ids::Instant::parse(now).unwrap();
        movement::Configuration::execution_day(reader, network, currency, now)
    };
    let (before, after) = ("2026-03-12T12:59:59.999Z", "2026-03-12T13:00:00.000Z");
    assert_eq!(day(&reader[1], "batch", before), None);
    let calendar = r#"{"weekend":[6,7],"holidays":[],"cutOffs":{"batch":"16:00"}}"#;
    let mut request = crate::draft("calendar", "default", calendar);
    request.title = Some(PersonalText::new("second".to_owned()));
    world.put(&module, request).await.unwrap();
    world.activate("second");
    for reader in &reader {
        assert!(reader.refresh(&mut world.ctx).await.unwrap());
    }
    let next = kit_ids::BusinessDate::parse("2026-03-13").unwrap();
    let [without_zone, reader, resting] = &reader[..] else {
        panic!("three readers")
    };
    let monday = kit_ids::BusinessDate::parse("2026-03-16").unwrap();
    assert_eq!(
        day(resting, "batch", after),
        Some(movement::ExecutionDay::On(monday))
    );
    assert_eq!(
        day(reader, "batch", before),
        Some(movement::ExecutionDay::Today)
    );
    assert_eq!(
        day(reader, "batch", after),
        Some(movement::ExecutionDay::On(next))
    );
    assert_eq!(day(reader, "instant", before), None);
    // Without the time zone of the country nobody knows whether it is too late.
    assert_eq!(day(without_zone, "batch", before), None);
}
