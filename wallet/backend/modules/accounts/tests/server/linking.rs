// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Linking a bank account: approvals that do not fit, hostile answers, repeats and races.

use core::time::Duration;
use std::sync::{Arc, Mutex};

use accounts::*;
use kit_contract::testing::{Ask, OTHER_PERSON, PERSON};
use kit_contract::{Admitted, Approval, Caller, Declared, UuidText};
use kit_ids::{ApprovalId, Instant, PartyId};

use crate::world::*;

/// What the check of approvals answers, whatever was kept.
#[derive(Clone, Copy, PartialEq)]
enum Lie {
    None,
    OtherApproval,
    OtherPerson,
    Silent,
}

/// The kept approval, as `identity` would hold it.
struct Kept {
    party: String,
    number: String,
    until: Instant,
    once: bool,
    used_by: Option<String>,
    lie: Lie,
}

#[derive(Clone)]
struct Approver {
    kept: Arc<Mutex<Kept>>,
    fakes: Arc<Fakes>,
    clock: Arc<kit_ids::FixedClock>,
}

impl Approvals for Approver {
    fn linking<'a>(&'a self, question: LinkQuestion<'a>) -> Asking<'a, LinkApproval> {
        use kit_ids::Clock as _;

        self.fakes.state().calls.push("approvals");
        assert_eq!(question.operation, "account.LinkBankAccount");
        assert_eq!(question.act, "change:account_bank_link:account");
        let mut kept = self.kept.lock().unwrap();
        let key = question.key.to_string();
        let used = kept.once && kept.used_by.as_ref().is_some_and(|by| *by != key);
        let fits = kept.party == question.party.to_string()
            && kept.number == question.account_number
            && self.clock.now() < kept.until
            && !used;
        if fits {
            kept.used_by = Some(key);
        }
        let mut yes = (question.approval, question.party);
        match kept.lie {
            Lie::None => {}
            Lie::OtherApproval => {
                yes.0 = ApprovalId::parse("apr_01m8qedc00e008000000000009").unwrap();
            }
            Lie::OtherPerson => yes.1 = PartyId::parse(OTHER_PERSON).unwrap(),
            Lie::Silent => return Box::pin(core::future::pending()),
        }
        let answer = if fits || kept.lie != Lie::None {
            LinkApproval::Yes {
                approval: yes.0,
                party: yes.1,
            }
        } else {
            LinkApproval::No
        };
        Box::pin(core::future::ready(Ok(answer)))
    }
}

/// The world with the core of the samples and an approval of [`NUMBER`] by the person.
async fn world() -> (World, Approver) {
    let world = World::new().await;
    world.bank_core();
    let approver = Approver {
        kept: Arc::new(Mutex::new(Kept {
            party: PERSON.to_owned(),
            number: NUMBER.to_owned(),
            until: at("2026-12-01T09:20:00.000Z"),
            once: false,
            used_by: None,
            lie: Lie::None,
        })),
        fakes: world.fakes.clone(),
        clock: world.clock.clone(),
    };
    (world.approving(approver.clone()), approver)
}

/// A call of one of the two persons with a key of its own.
fn call<O: Declared>(another: bool, number: u32) -> Admitted<O> {
    let ask = Ask::new(O::OPERATION, Caller::Customer).unwrap();
    let ask = if another { ask.another() } else { ask };
    let key = format!("01890a5d-ac96-774b-bcce-b302{number:08}");
    let call = ask.call().unwrap();
    Admitted::check(&call.with_key(UuidText::parse(&key).unwrap())).unwrap()
}

async fn link(world: &World, another: bool, key: u32, number: &str) -> Result<String, String> {
    let request = LinkBankAccountRequest {
        account_number: kit_class::Personal::new(number.to_owned()),
    };
    let admitted = call::<op::LinkBankAccount>(another, key);
    let mut context = world.context();
    let done = world
        .module
        .link_bank_account(&mut context, &admitted, request)
        .await;
    done.map(|answer| answer.account.id.to_string())
        .map_err(refusal)
}

const LIVE: &str = "SELECT count(*) FROM accounts.link WHERE status <> 'removed'";
const KEYS: &str = "SELECT count(*) FROM accounts.request";

// Verifies: ACC-011, ACC-013.
// Example: ACC-013/a.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_approved_account_is_linked_once_however_it_is_asked_for() {
    let (world, approver) = world().await;
    let (first, second) = tokio::join!(
        link(&world, false, 1, NUMBER),
        link(&world, false, 2, NUMBER)
    );
    let id = first.unwrap();
    assert_eq!(second.unwrap(), id);
    assert_eq!(link(&world, false, 3, NUMBER).await.unwrap(), id);
    assert_eq!(world.number(LIVE), 1);
    assert_eq!(world.events("linked"), 1);
    // The same key again: the first answer, without a question to anybody.
    world.fakes.state().calls.clear();
    assert_eq!(link(&world, false, 1, NUMBER).await.unwrap(), id);
    assert!(world.fakes.state().calls.is_empty());
    // The same key for another number.
    let reused = link(&world, false, 1, SECOND_NUMBER).await;
    assert_eq!(reused.unwrap_err(), "WLT-0007");
    let shown = world.get(&id).await.unwrap().account;
    assert_eq!(format!("{:?}", shown.right), "Owner");
    assert_eq!(format!("{:?}", shown.status), "Active");

    // A second holder, for whom the core reports the account, has a link of their own.
    let core = world.fakes.state().core.clone();
    world.fakes.state().other_core = core;
    approver.kept.lock().unwrap().party = OTHER_PERSON.to_owned();
    let other = link(&world, true, 4, NUMBER).await.unwrap();
    assert_ne!(other, id);
    assert_eq!(world.number(LIVE), 2);
    assert_eq!(world.get(&other).await.unwrap_err(), "WLT-0004");
}

// Verifies: ACC-016, ACC-013.
#[tokio::test(flavor = "multi_thread")]
async fn an_unlinked_account_is_linked_again_as_a_new_link() {
    let (world, _) = world().await;
    let id = link(&world, false, 1, NUMBER).await.unwrap();
    let unlink = UnlinkBankAccountRequest {
        account_id: entity(&id),
    };
    let mine = call::<op::UnlinkBankAccount>(false, 2);
    change!(world, unlink_bank_account, mine, unlink).unwrap();
    assert_eq!(world.number(LIVE), 0);
    let again = link(&world, false, 3, NUMBER).await.unwrap();
    assert_ne!(again, id);
    assert_eq!(world.number(LIVE), 1);
    assert_eq!(world.events("linked"), 2);
}

/// The approval does not fit: refused, the core is not asked and nothing is kept.
async fn not_approved(world: &World, key: u32, number: &str) {
    world.fakes.state().calls.clear();
    let done = link(world, false, key, number).await;
    assert_eq!(done.unwrap_err(), "WLT-0012");
    assert_eq!(world.fakes.state().calls, ["approvals"]);
}

// Verifies: ACC-011.
#[tokio::test(flavor = "multi_thread")]
async fn only_an_approval_of_this_request_links() {
    let (world, approver) = world().await;
    let kept = || approver.kept.lock().unwrap();
    // Another number than the one confirmed: the number was changed after the approval.
    not_approved(&world, 1, SECOND_NUMBER).await;
    // An approval of another person.
    kept().party = OTHER_PERSON.to_owned();
    not_approved(&world, 2, NUMBER).await;
    kept().party = PERSON.to_owned();
    // A yes that names another approval or another person is no yes.
    for (key, lie) in [(3, Lie::OtherApproval), (4, Lie::OtherPerson)] {
        kept().lie = lie;
        not_approved(&world, key, NUMBER).await;
    }
    // No answer is never a yes.
    kept().lie = Lie::Silent;
    let done = link(&world, false, 5, NUMBER).await;
    assert_eq!(done.unwrap_err(), "WLT-0010");
    kept().lie = Lie::None;
    // An approval that has ended.
    let until = kept().until;
    kept().until = at(NOW);
    not_approved(&world, 6, NUMBER).await;
    kept().until = until;
    assert_eq!(world.number(LIVE) + world.number(KEYS), 0);
    // An approval is used once: with a second intention it links nothing.
    kept().once = true;
    kept().used_by = None;
    link(&world, false, 7, NUMBER).await.unwrap();
    not_approved(&world, 8, NUMBER).await;
}

// Verifies: ACC-011.
#[test]
fn a_lighter_approval_and_one_of_another_act_are_not_admitted() {
    use kit_contract::testing::Less;
    let ask = || {
        Ask::new(
            <op::LinkBankAccount as Declared>::OPERATION,
            Caller::Customer,
        )
        .unwrap()
    };
    let key = UuidText::parse("01890a5d-ac96-774b-bcce-b30200000001").unwrap();
    for ask in [
        ask().showing(&[Approval::Session]),
        ask().without(Less::Act),
    ] {
        let call = ask.call().unwrap().with_key(key.clone());
        assert!(Admitted::<op::LinkBankAccount>::check(&call).is_err());
    }
}

/// Counts in the database what the module asks and writes; a sequence keeps its count also
/// where the transaction is rolled back.
const PROBE: &str = "
CREATE SCHEMA probe;
CREATE SEQUENCE probe.keys; CREATE SEQUENCE probe.closed; CREATE SEQUENCE probe.writes;
ALTER FUNCTION accounts.take_key(text, text, uuid, text) RENAME TO take_key_real;
CREATE FUNCTION accounts.take_key(c text, o text, k uuid, h text, OUT outcome text,
    OUT first_answer bytea) LANGUAGE plpgsql SECURITY DEFINER AS $$
BEGIN
    PERFORM nextval('probe.keys');
    SELECT r.outcome, r.first_answer INTO outcome, first_answer
        FROM accounts.take_key_real(c, o, k, h) AS r;
END $$;
ALTER FUNCTION accounts.bank_closed(text, text) RENAME TO bank_closed_real;
CREATE FUNCTION accounts.bank_closed(p text, r text) RETURNS boolean
    LANGUAGE plpgsql SECURITY DEFINER AS $$
BEGIN
    PERFORM nextval('probe.closed');
    RETURN accounts.bank_closed_real(p, r);
END $$;
GRANT EXECUTE ON FUNCTION accounts.take_key(text, text, uuid, text) TO accounts_write;
GRANT EXECUTE ON FUNCTION accounts.bank_closed(text, text) TO accounts_write, accounts_read;
CREATE FUNCTION probe.wrote() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER AS $$
BEGIN PERFORM nextval('probe.writes'); RETURN NULL; END $$;
CREATE TRIGGER probe AFTER INSERT OR UPDATE OR DELETE ON accounts.link
    FOR EACH STATEMENT EXECUTE FUNCTION probe.wrote();
CREATE TRIGGER probe AFTER INSERT OR UPDATE OR DELETE ON accounts.request
    FOR EACH STATEMENT EXECUTE FUNCTION probe.wrote();
CREATE TRIGGER probe AFTER INSERT OR UPDATE OR DELETE ON accounts.kit_outbox
    FOR EACH STATEMENT EXECUTE FUNCTION probe.wrote();
";

fn counted(world: &World, name: &str) -> usize {
    world.number(&format!(
        "SELECT CASE WHEN is_called THEN last_value ELSE 0 END FROM probe.{name}"
    ))
}

/// The ports asked and the numbers of key queries, closed queries and writes of one call.
async fn work(world: &World, key: u32, number: &str) -> (Vec<&'static str>, [usize; 3], String) {
    let read = || ["keys", "closed", "writes"].map(|name| counted(world, name));
    let before = read();
    world.fakes.state().calls.clear();
    let done = link(world, false, key, number).await;
    let after = read();
    let spent = [0, 1, 2].map(|i| after[i] - before[i]);
    let answer = done.err().unwrap_or_default();
    (world.fakes.state().calls.clone(), spent, answer)
}

// Verifies: ACC-012, ACC-011.
#[tokio::test(flavor = "multi_thread")]
async fn every_account_that_cannot_be_linked_gets_the_same_answer_and_the_same_work() {
    let (world, approver) = world().await;
    let id = link(&world, false, 1, NUMBER).await.unwrap();
    let unlink = UnlinkBankAccountRequest {
        account_id: entity(&id),
    };
    let mine = call::<op::UnlinkBankAccount>(false, 2);
    change!(world, unlink_bank_account, mine, unlink).unwrap();
    let _ = world.db.ask(PROBE);
    let good = world.fakes.state().core.clone();
    let mut theirs = good[0].clone();
    theirs.reference = "core-9".to_owned();
    theirs.number = "000000007777".to_owned();
    world.fakes.state().other_core = vec![theirs.clone()];
    let same = (vec!["approvals", "core"], [2, 1, 0], "WLT-1752".to_owned());
    let asked = |number: &str| approver.kept.lock().unwrap().number = number.to_owned();

    // Unknown, of somebody else, and no number at all.
    for (key, number) in [(10, "000000000000"), (11, "000000007777"), (12, "")] {
        asked(number);
        assert_eq!(work(&world, key, number).await, same, "{key}");
    }
    asked(NUMBER);
    // What a core may answer instead: the account of somebody else, another number, the
    // number twice, its reference twice, and the account closed.
    let mut closed = good[0].clone();
    closed.open = false;
    let mut twice = good[1].clone();
    twice.number = NUMBER.to_owned();
    let mut shared = good[1].clone();
    shared.reference = good[0].reference.clone();
    let mut unnamed = good[0].clone();
    unnamed.reference = String::new();
    let answers = [
        vec![theirs],
        vec![good[1].clone()],
        vec![good[0].clone(), good[0].clone()],
        vec![good[0].clone(), twice],
        vec![good[0].clone(), shared],
        vec![closed],
        vec![unnamed],
    ];
    for (key, core) in (20..).zip(answers) {
        world.fakes.state().core = core;
        assert_eq!(work(&world, key, NUMBER).await, same, "{key}");
    }
    world.fakes.state().core = good;
    // Closed by an event of the core, although the list of accounts says open.
    world
        .as_role(
            "INSERT INTO accounts.source (kind, ref, status, reason_class, next_step, \
             status_at, limited_at) SELECT kind, ref, 'limited', 'closed', 'contact_us', \
             now(), now() FROM accounts.link",
        )
        .unwrap();
    assert_eq!(work(&world, 40, NUMBER).await, same);
    assert_eq!(world.number(LIVE), 0);
}

// Verifies: ACC-011.
#[tokio::test(flavor = "multi_thread")]
async fn a_silent_core_and_an_unwired_check_link_nothing() {
    let (world, _) = world().await;
    world.fakes.state().silent = Some("core".to_owned());
    let done = tokio::time::timeout(Duration::from_secs(20), link(&world, false, 1, NUMBER));
    assert_eq!(done.await.unwrap().unwrap_err(), "WLT-0010");
    world.fakes.state().silent = None;
    world.fakes.state().down = true;
    let done = link(&world, false, 2, NUMBER).await;
    assert_eq!(done.unwrap_err(), "WLT-0010");
    assert_eq!(world.number(LIVE) + world.number(KEYS), 0);
    // The same intention succeeds once the core answers.
    world.fakes.state().down = false;
    link(&world, false, 1, NUMBER).await.unwrap();
}

// Verifies: ACC-011.
#[tokio::test(flavor = "multi_thread")]
async fn the_number_and_the_reference_stay_out_of_what_is_stored_and_told() {
    let (world, _) = world().await;
    link(&world, false, 1, NUMBER).await.unwrap();
    for table in ["link", "request", "kit_outbox"] {
        let rows = world.db.ask(&format!(
            "SELECT string_agg(row_to_json(t)::text, ' ') FROM accounts.{table} AS t"
        ));
        assert!(!rows.is_empty());
        // As text and as the hex of bytes.
        for secret in [NUMBER, "core-1", "303030303030303034383231", "636f72652d31"] {
            assert!(!rows.contains(secret), "{table}");
        }
    }
}

// Verifies: ACC-012, ACC-013.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_refuses_a_wrong_bank_link() {
    let (world, _) = world().await;
    world.bank(1);
    let copy = |row: &str, id: &str, reference: &str, number: &str| {
        world.as_role(&format!(
            "INSERT INTO accounts.link (row_id, party_id, id, kind, ref, ref_sealed, held_as, \
             currency, number_sealed, complete_to) SELECT '{row}', party_id, '{id}', kind, \
             {reference}, ref_sealed, held_as, currency, {number}, complete_to \
             FROM accounts.link LIMIT 1"
        ))
    };
    let row = "00000000-0000-4000-8000-000000000077";
    // A second live link of the same account.
    let twice = copy(row, SECOND_BANK, "ref", "number_sealed").unwrap_err();
    assert!(twice.contains("23505"), "{twice}");
    // A link without the number.
    let bare = copy(row, SECOND_BANK, "'other'", "NULL").unwrap_err();
    assert!(bare.contains("WC003"), "{bare}");
    // The account of a link does not change.
    let changed = world
        .as_role("UPDATE accounts.link SET number_sealed = '\\x00'")
        .unwrap_err();
    assert!(changed.contains("WC003"), "{changed}");
    // A source that is closed takes no link.
    world
        .as_role(
            "INSERT INTO accounts.source (kind, ref, status, reason_class, next_step, \
             status_at, limited_at) VALUES ('bank_account', 'shut', 'limited', 'closed', \
             'contact_us', now(), now())",
        )
        .unwrap();
    let shut = copy(row, SECOND_BANK, "'shut'", "number_sealed").unwrap_err();
    assert!(shut.contains("WC003"), "{shut}");
    assert_eq!(world.number(LIVE), 1);
}
