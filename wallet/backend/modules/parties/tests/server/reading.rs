// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading personal data.

use kit_contract::{Caller, Module, Value};
use parties::{PartyApi, PartyNameResult, Settings, op};

use crate::world::{World, admitted, request, system, told, write};

macro_rules! read {
    ($world:expr, $method:ident, $admitted:expr, $json:expr) => {{
        let admitted = $admitted;
        let answer = $world
            .parties
            .$method(
                &mut $world.context(),
                &admitted,
                crate::world::request($json),
            )
            .await;
        crate::world::told(answer)
    }};
}

pub(crate) use read;

pub(crate) fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn get(party: &str, purpose: &str, fields: &[&str]) -> Value {
    Value::from_iter([
        ("partyId", Value::from(party)),
        ("purpose", Value::from(purpose)),
        ("fields", Value::from(fields.to_vec())),
        ("reasonCode", Value::from("call_back")),
    ])
}

fn of_module(module: Module) -> kit_contract::Admitted<op::Get> {
    admitted(Caller::System, module, None).unwrap()
}

pub(crate) async fn with_phone(world: &World, given: &str, phone: &str) -> String {
    let party = world.person(given, "Bekele", "1990-04-02").await.unwrap();
    let body = json(&format!(
        r#"{{"partyId":"{party}","type":"PARTY_CONTACT_TYPE_PHONE","value":"{phone}",
        "method":"PARTY_CONTACT_METHOD_OTP","primary":true}}"#
    ));
    write!(world, add_contact, system::<op::AddContact>(), body).unwrap();
    party
}

/// A statement as the role that the module signs in with.
pub(crate) fn as_module(world: &World, statement: &str) -> Result<String, String> {
    by_hand(world, Some("party_write"), statement)
}

/// A statement with a cause, as a role or else as the administrator.
pub(crate) fn by_hand(
    world: &World,
    role: Option<&str>,
    statement: &str,
) -> Result<String, String> {
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'party.Update', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let role = role.map_or_else(|| "SELECT 1".to_owned(), |r| format!("SET LOCAL ROLE {r}"));
    world
        .db
        .psql("postgres", &["BEGIN", cause, &role, statement, "COMMIT"])
}

// Verifies: PTY-040. Example: PTY-040/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_module_reads_only_its_registered_fields() {
    let world = World::new().await;
    let party = with_phone(&world, "Abebe", "+251911000001").await;
    let ask = |module, purpose, fields: &[&str]| (of_module(module), get(&party, purpose, fields));
    for (module, purpose, field) in [
        (Module::Insights, "spending", "date_of_birth"),
        (Module::Insights, "membership", "date_of_birth"),
        (Module::Identity, "statement", "phone"),
        (Module::Identity, "sign_in", "identity_number"),
        (Module::Movement, "instruction", "name_display"),
        (Module::Business, "counterparty", "address"),
        (Module::Messages, "delivery", "address"),
    ] {
        let (who, body) = ask(module, purpose, &[field, "language"]);
        let refused = read!(world, get, who, body).unwrap_err();
        assert!(
            refused.contains("WLT-1312"),
            "{module:?} {field}: {refused}"
        );
    }
    assert_eq!(world.sql("SELECT count(*) FROM party.alert"), "7");
    assert_eq!(world.sql("SELECT count(*) FROM party.reading"), "0");
    let (who, body) = ask(Module::Identity, "sign_in", &["phone", "date_of_birth"]);
    let data = read!(world, get, who, body).unwrap().data;
    assert!(data.names.is_empty() && data.date_of_birth.is_some());
    assert_eq!(data.contacts.len(), 1);
    assert_eq!(world.sql("SELECT count(*) FROM party.reading"), "1");
}

// Verifies: PTY-040, PTY-041.
#[tokio::test(flavor = "multi_thread")]
async fn a_person_reads_nobody_else_and_masks_hide() {
    let world = World::new().await;
    let other = with_phone(&world, "Abebe", "+251911000002").await;
    let customer = admitted::<op::Get>(Caller::Customer, Module::Identity, None).unwrap();
    let refused = read!(world, get, customer, get(&other, "own", &["phone"])).unwrap_err();
    assert!(refused.contains("WLT-1300"), "{refused}");
    for caller in [
        Caller::Customer,
        Caller::Agent,
        Caller::Merchant,
        Caller::Business,
    ] {
        let who = admitted::<op::GetMasked>(caller, Module::Identity, None).unwrap();
        let body = json(&format!(r#"{{"partyId":"{other}"}}"#));
        let refused = read!(world, get_masked, who, body).unwrap_err();
        assert!(refused.contains("WLT-1300"), "{caller:?}: {refused}");
    }
    // Trying IDs one after another tells a person nothing: every answer is the same.
    let who = admitted::<op::GetMasked>(Caller::Customer, Module::Identity, None).unwrap();
    let guessed = json(r#"{"partyId":"pty_01jv000000e00800000000000g"}"#);
    let refused = read!(world, get_masked, who, guessed).unwrap_err();
    assert!(refused.contains("WLT-1300"), "{refused}");
    // `movement` gets the masked name and the level, and nothing that identifies.
    let movement = admitted::<op::GetMasked>(Caller::System, Module::Movement, None).unwrap();
    let body = json(&format!(r#"{{"partyId":"{other}"}}"#));
    let view = read!(world, get_masked, movement, body).unwrap().party;
    let shown = crate::world::text(view.display_name.as_ref().unwrap());
    assert_eq!(
        (shown.as_str(), view.party_id.to_string()),
        ("Ab• Be•", other.clone())
    );
    let staff = admitted::<op::GetMasked>(Caller::Staff, Module::Support, None).unwrap();
    let body = json(&format!(r#"{{"partyId":"{other}"}}"#));
    let view = read!(world, get_masked, staff, body).unwrap().party;
    let shown = crate::world::text(view.display_name.as_ref().unwrap());
    assert_eq!(shown, "Ab• Be•");
    assert_eq!(crate::world::text(view.phone.as_ref().unwrap()), "•••• 02");
}

// Verifies: PTY-042, PTY-043. Example: PTY-043/a.
#[tokio::test(flavor = "multi_thread")]
async fn staff_reach_their_daily_limit_also_at_the_same_time() {
    let settings = Settings {
        staff_reveal_daily_max: 1,
        ..Settings::default()
    };
    let world = World::with(settings, None, 10_000).await;
    let first = with_phone(&world, "Abebe", "+251911000003").await;
    let second = with_phone(&world, "Kebede", "+251911000004").await;
    let staff = || admitted::<op::Get>(Caller::Staff, Module::Support, None).unwrap();
    let reveal = |party: &str| {
        let (who, body) = (staff(), request(get(party, "support_case", &["phone"])));
        let (world, mut ctx) = (&world, world.context());
        async move { told(world.parties.get(&mut ctx, &who, body).await) }
    };
    let (a, b) = tokio::join!(reveal(&first), reveal(&second));
    assert_eq!(u8::from(a.is_ok()) + u8::from(b.is_ok()), 1);
    let refused = a.err().or(b.err()).unwrap();
    assert!(refused.contains("WLT-1313"), "{refused}");
    let who = world.sql("SELECT kind FROM party.alert");
    assert_eq!(who, "reveal_limit");
    let done = world.sql(
        "SELECT count(*) FROM party.reading WHERE principal LIKE 'stf_%' \
         AND reason_code = 'call_back' AND fields = '{phone}'",
    );
    assert_eq!(done, "1");
}

// Verifies: TRF-011 (I, S), TRF-012 (S), PTY-040 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_typed_name_is_compared_and_the_right_one_told_only_when_nearly_known() {
    let world = World::new().await;
    let party = with_phone(&world, "Abebe", "+251911000002").await;
    let compare = |party: &str, name: &str| {
        Value::from_iter([("partyId", Value::from(party)), ("name", Value::from(name))])
    };
    let who = || admitted::<op::CompareName>(Caller::System, Module::Transfers, None).unwrap();
    for (typed, result, told) in [
        ("abebe BEKELE", PartyNameResult::Match, None),
        (
            "Abebe Bekelle",
            PartyNameResult::CloseMatch,
            Some("Abebe Bekele"),
        ),
        ("Abebe", PartyNameResult::NoMatch, None),
        ("Kebede Alemu", PartyNameResult::NoMatch, None),
    ] {
        let found = read!(world, compare_name, who(), compare(&party, typed)).unwrap();
        assert_eq!(found.result, result, "{typed}");
        let right = found.right_name.as_ref().map(crate::world::text);
        assert_eq!(right.as_deref(), told, "{typed}");
    }
    // Every look at the name is recorded, whatever came out.
    let seen = "SELECT count(*) FROM party.reading WHERE operation = 'party.CompareName'";
    assert_eq!(world.sql(seen), "4");
    for empty in [" . ", "a b c d e f g h i j k l m"] {
        let refused = read!(world, compare_name, who(), compare(&party, empty)).unwrap_err();
        assert!(refused.contains("WLT-1301"), "{empty}: {refused}");
    }
    let nobody = compare("pty_01jv000000e00800000000000g", "Abebe Bekele");
    let refused = read!(world, compare_name, who(), nobody).unwrap_err();
    assert!(refused.contains("WLT-1300"), "{refused}");
    // No other module and no person compares.
    assert!(admitted::<op::CompareName>(Caller::System, Module::Payments, None).is_none());
    assert!(admitted::<op::CompareName>(Caller::Customer, Module::Identity, None).is_none());
}

// Verifies: ARC-062.
#[tokio::test(flavor = "multi_thread")]
async fn a_foreign_and_an_unknown_party_are_refused_alike() {
    let world = World::new().await;
    let other = with_phone(&world, "Abebe", "+251911000002").await;
    let none = "pty_01jv000000e00800000000000g";
    let count = "SELECT count(*) FROM party.kit_outbox";
    let before = world.db.ask(count);
    let caller = || admitted::<op::Get>(Caller::Customer, Module::Identity, None).unwrap();
    let a = read!(world, get, caller(), get(&other, "own", &["phone"]));
    let b = read!(world, get, caller(), get(none, "own", &["phone"]));
    assert_eq!(a.unwrap_err(), b.unwrap_err());
    let caller = || admitted::<op::GetMasked>(Caller::Customer, Module::Identity, None).unwrap();
    let body = |id: &str| json(&format!(r#"{{"partyId":"{id}"}}"#));
    let a = read!(world, get_masked, caller(), body(&other));
    let b = read!(world, get_masked, caller(), body(none));
    assert_eq!(a.unwrap_err(), b.unwrap_err());
    let caller =
        || admitted::<op::ListRelations>(Caller::Customer, Module::Identity, None).unwrap();
    let of = |id: &str| json(&format!(r#"{{"entityRef":"{id}"}}"#));
    let a = read!(world, list_relations, caller(), of(&other));
    let b = read!(world, list_relations, caller(), of(none));
    assert_eq!(a.unwrap_err(), b.unwrap_err());
    assert_eq!(world.db.ask(count), before);
}
