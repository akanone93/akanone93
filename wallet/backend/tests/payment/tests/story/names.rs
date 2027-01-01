// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Persons of every writing system: the name that somebody gives is the name that is kept.

use parties::PartyNameScript;
use testdata::{Rng, SCRIPTS, person_name};

use crate::join::{names_of, onboard_as};
use crate::world::World;

// Verifies: VER-022 (E).
#[tokio::test(flavor = "multi_thread")]
async fn a_person_of_each_script_keeps_the_name_as_it_was_given() {
    let world = World::new(1_000_000).await;
    let mut rng = Rng::new(22);
    // The first six have a script each; then the shortest, the longest and one of two directions.
    for index in 0..=8 {
        let given = person_name(&mut rng, index);
        if let Some(script) = usize::try_from(index).ok().and_then(|i| SCRIPTS.get(i)) {
            assert!(
                script.parts.iter().any(|p| given.contains(p)),
                "{}",
                script.name
            );
        }
        let number = format!("+9997000{:05}", world.next());
        let party = onboard_as(&world, "Alpha", &number, Some(&given)).await;
        let names = names_of(&world, party).await;
        let local = names.iter().find(|(s, _)| *s == PartyNameScript::Local);
        assert_eq!(local.map(|(_, name)| name.as_str()), Some(given.as_str()));
        assert_eq!(names.len(), 2);
    }
}
