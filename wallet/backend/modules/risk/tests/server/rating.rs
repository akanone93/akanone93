// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rating: no person lowers it alone, and it never tells of a case.

use kit_contract::Refusal;
use risk::{Profile, RiskApi, RiskError, RiskRatingState, op};

use crate::staff::{ANNA, BORIS, by, code, request, run};
use crate::world::{PARTY, World};

impl World {
    async fn rate(&self, key: u32, second: bool, action: &str, rating: Option<&str>) -> String {
        let call = by::<op::SetRating>(ANNA, second.then_some(BORIS), key);
        let mut body = serde_json::json!({"partyId":PARTY,"reasonCode":"checked",
            "action":format!("RISK_RATING_ACTION_{action}")});
        if let Some(rating) = rating {
            body["rating"] = format!("RISK_RATING_{rating}").into();
        }
        let body = request::<op::SetRating>(body);
        code(run!(self, set_rating, call, body))
    }

    fn stored_rating(&self) -> String {
        self.db
            .ask("SELECT rating || ' ' || state FROM risk.rating")
    }

    async fn factor_changed(&self, public: &str) {
        *self.around.profile.lock().unwrap() = Some(Profile {
            country: Some("CM".to_owned()),
            occupation: Some("employed".to_owned()),
            product: Some("wallet".to_owned()),
            channel: Some("app".to_owned()),
            public_function: Some(public.to_owned()),
        });
        let data = serde_json::json!({"partyId": PARTY});
        let id = format!("evt-{public}");
        crate::upkeep::event(self, "party.changed", &id, data).await;
        self.upkeep().await;
    }
}

// Verifies: RSK-071, RSK-072, RSK-073.
#[tokio::test]
async fn a_high_rating_waits_for_two_persons_and_one_lowers_nothing() {
    let world = World::new(&[]).await;
    world.factor_changed("former").await;
    assert_eq!(world.stored_rating(), "high awaiting_acceptance");
    assert_eq!(world.case_of("rating").1, "1");
    assert_ne!(world.rate(1, false, "ACCEPT", None).await, "done");
    let calculated = "UPDATE risk.rating SET rating = 'low', set_by = 'calculation'";
    world.denied(calculated, "WC003", "a calculation does not do this");
    let one = "UPDATE risk.rating SET state = 'current', set_by = 'staff',
        first_staff = 'stf_1', second_staff = 'stf_1'";
    world.denied(one, "WC003", "two other persons decide this rating");
    assert_eq!(world.rate(2, true, "ACCEPT", None).await, "done");
    assert_eq!(world.stored_rating(), "high current");
    let closed = "SELECT result FROM risk.case_file WHERE kind = 'rating'";
    assert_eq!(world.db.ask(closed), "accepted");
    assert_ne!(world.rate(3, false, "LOWER", Some("LOW")).await, "done");
    // Who raised it does not lower it, also not with a second person.
    assert_eq!(
        world.rate(4, false, "RAISE", Some("PROHIBITED")).await,
        "done"
    );
    let own = world.rate(5, true, "LOWER", Some("LOW")).await;
    assert!(own.contains("CONFLICT_OF_INTEREST"), "{own}");
    world.factor_changed("none").await;
    assert_eq!(world.stored_rating(), "prohibited current");
}

// Verifies: RSK-070, RSK-084.
#[tokio::test]
async fn the_view_shows_the_parts_but_never_the_behaviour() {
    let world = World::new(&[]).await;
    world.factor_changed("none").await;
    let call = by::<op::GetPartyRating>(ANNA, None, 1);
    let body = request::<op::GetPartyRating>(serde_json::json!({"partyId":PARTY}));
    let mut ctx = world.context();
    let found: Result<_, Refusal<RiskError>> =
        world.module.get_party_rating(&mut ctx, &call, body).await;
    let shown = found.unwrap().rating;
    assert_eq!(shown.state, RiskRatingState::Current);
    let factors: Vec<&str> = shown.factors.iter().map(|f| f.factor.as_str()).collect();
    assert!(
        !factors.contains(&"behaviour") && factors.len() == 5,
        "{factors:?}"
    );
}
