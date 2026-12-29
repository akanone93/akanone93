// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a removal still owes to other parts, how many persons one phone serves, and an end that
//! commits late.

use identity::{IdentityError as E, WatchEndedRequest, op};
use kit_contract::{Caller, testing::admitted};
use kit_jobs::Ran;

use crate::newphone::{count, finish, joining, module_error, remove, with_pin};
use crate::phone::trusted;
use crate::world::World;

// Verifies: IDN-042.
#[tokio::test(flavor = "multi_thread")]
async fn the_end_of_the_keys_is_repeated_until_both_parts_confirm() {
    let world = World::new().await;
    trusted(&world);
    let joining = joining(&world).await;
    let world = with_pin(world, &joining);
    finish(&world, &joining, None).await.unwrap();
    remove(&world, joining.registered.device_id).await;
    remove(&world, joining.registered.device_id).await;
    assert_eq!(count(&world, "kit_jobs WHERE state = 'open'"), "1");

    // The guard does not answer: the job stays.
    let ran = world.sign_in.run_job(&world.database).await.unwrap();
    assert!(matches!(ran, Some(Ran::Again(_))), "{ran:?}");
    assert_eq!(count(&world, "kit_jobs WHERE state = 'open'"), "1");

    *world.answers.guard_ends.lock().unwrap() = Some(true);
    world.clock.set(at(&world, 3_600));
    let ran = world.sign_in.run_job(&world.database).await.unwrap();
    assert_eq!(ran, Some(Ran::Done));
    assert_eq!(count(&world, "kit_jobs WHERE state = 'open'"), "0");
    let approval = joining.keys.approval_key.thumbprint();
    assert_eq!(*world.answers.ended_keys.lock().unwrap(), [approval]);
}

fn at(world: &World, seconds: i64) -> kit_ids::Instant {
    let millis = world.now().unix_millis() + seconds * 1000;
    kit_ids::Instant::from_unix_millis(millis).unwrap()
}

/// Another person whose phone the platform names as this one.
fn other_person(world: &World, number: u8) {
    let party = format!("00000000-0000-7000-8000-0000000000{number:02}");
    world.write(&format!(
        "INSERT INTO identity.access (party_id) VALUES ('{party}')"
    ));
    world.write(&format!(
        "INSERT INTO identity.device (id, party_id, platform_device_id, registered_at)
         VALUES (gen_random_uuid(), '{party}', 'hw-1', now())"
    ));
}

// Verifies: IDN-044.
// Example: IDN-044/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_serves_no_more_persons_than_the_setting_allows() {
    let world = World::new().await;
    trusted(&world);
    other_person(&world, 1);
    other_person(&world, 2);
    *world.answers.platform.lock().unwrap() = Some("hw-1".to_owned());
    let joining = joining(&world).await;
    let world = with_pin(world, &joining);
    let refused = finish(&world, &joining, None).await;
    assert_eq!(module_error(refused), E::TooManyPersons);
    assert_eq!(count(&world, "device"), "3");
}

// Verifies: IDN-024.
#[tokio::test(flavor = "multi_thread")]
async fn an_end_that_commits_late_is_never_left_out() {
    let world = World::new().await;
    let held = "DO $$ BEGIN
        INSERT INTO identity.ended (kind, subject, reason)
        VALUES ('key', 'held_key', 'removed');
        WHILE NOT EXISTS (SELECT FROM identity.attempt) LOOP PERFORM pg_sleep(0.02); END LOOP;
    END $$";
    std::thread::scope(|scope| {
        let writer = scope.spawn(|| world.write(held));
        let asleep = "SELECT count(*) FROM pg_stat_activity WHERE wait_event = 'PgSleep'";
        while world.db.ask(asleep) == "0" {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        world.write(
            "INSERT INTO identity.ended (kind, subject, reason)
             VALUES ('key', 'later_key', 'removed')",
        );
        let first = tokio::task::block_in_place(|| watch(&world, None));
        assert_eq!(keys(&first), ["later_key"]);
        world.write(
            "INSERT INTO identity.attempt (kind, key_hash, window_at, count)
             VALUES ('address', sha256('go'), date_trunc('hour', now()), 1)",
        );
        writer.join().unwrap();
        let next = tokio::task::block_in_place(|| watch(&world, Some(first.position.clone())));
        assert!(keys(&next).contains(&"held_key".to_owned()), "{next:?}");
    });
}

fn keys(answer: &identity::WatchEndedResponse) -> Vec<String> {
    let keys = answer.ended.iter().filter_map(|end| end.key.as_ref());
    keys.map(|key| key.as_str().to_owned()).collect()
}

fn watch(world: &World, after: Option<kit_contract::Token>) -> identity::WatchEndedResponse {
    let admitted = admitted::<op::WatchEnded>(Caller::System).unwrap();
    let request = WatchEndedRequest {
        after,
        lists_from: None,
    };
    let mut context = world.context();
    let asked = world.sign_in.watch_ended(&mut context, &admitted, request);
    tokio::runtime::Handle::current().block_on(asked).unwrap()
}
