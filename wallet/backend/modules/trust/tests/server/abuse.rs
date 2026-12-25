// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Faults and the closing of an account.

use kit_contract::shared::closure::{self, ClosureParticipant};
use kit_contract::testing::{Ask, admitted};
use kit_contract::{Admitted, Caller, Declared, UuidText};
use kit_ids::CaseId;
use trust::{ServiceLevel, TrustFirstPayment, TrustRelationState, TrustReportKind};

use crate::calls::nothing;
use crate::people::{first, of, scope};
use crate::report::{inside, payment, request};
use crate::world::{OTHER, OWNER, PERSON, World, module, party};

impl World {
    async fn obligations(&self, who: &str) -> Vec<closure::Obligation> {
        let ask = admitted::<closure::op::ListObligations>(Caller::System).unwrap();
        let asked = closure::ListObligationsRequest {
            party_id: party(who),
        };
        let mut ctx = self.context();
        let done = self.module.list_obligations(&mut ctx, &ask, asked).await;
        done.unwrap().obligations
    }

    /// A closing with a key of its own.
    async fn close(&self, who: &str, key_no: u32) {
        let call = Ask::new(closure::op::Close::OPERATION, Caller::System).unwrap();
        let call = call
            .call()
            .unwrap()
            .with_key(UuidText::parse(&format!("00000000-0000-4000-8000-{key_no:012}")).unwrap());
        let ask = Admitted::<closure::op::Close>::check(&call).unwrap();
        let asked = closure::CloseRequest {
            party_id: party(who),
            closure_id: CaseId::parse("cas_01m8qedc00e008000000000001").unwrap(),
        };
        let mut ctx = self.context();
        let done = self.module.close(&mut ctx, &ask, asked).await;
        done.map(drop).unwrap();
    }
}

// Verifies: TRS-084.
#[tokio::test(flavor = "multi_thread")]
async fn at_a_reduced_level_nothing_is_loosened_and_everything_can_be_stopped() {
    let world = World::new().await;
    let active = world.trusted().await;
    let off = first(TrustFirstPayment::Off, None);
    world.choose(OWNER, off).await.unwrap();
    let at_once = first(TrustFirstPayment::AtOnce, None);
    let mut higher = scope(OTHER, 900);
    higher.relation_id = Some(active.relation_id);
    for (level, code) in [
        (Some(ServiceLevel::Safe), "WLT-0017"),
        (Some(ServiceLevel::ReadOnly), "WLT-0017"),
        (None, "WLT-0010"),
    ] {
        world.stub.state().level = level;
        let choice = world.choose(OWNER.plus(11), at_once.clone()).await;
        assert_eq!(choice, Err(code.to_owned()));
        let removal = world.remove(OWNER.plus(12), &active, false).await;
        assert_eq!(removal.unwrap_err(), code);
        let looser = world.invite(OWNER.plus(13), higher.clone()).await;
        assert_eq!(looser.unwrap_err(), code);
    }
    world.stub.state().level = Some(ServiceLevel::Safe);
    // A stricter scope, a stop and keeping it still work.
    let mut lower = scope(OTHER, 100);
    lower.relation_id = Some(active.relation_id);
    let tighter = world.invite(OWNER.plus(14), lower).await.unwrap();
    assert_eq!(tighter.above.minor_units(), 100);
    world.set_as(OWNER, nothing()).await.unwrap();
    world.keep(OWNER, false).await.unwrap();
}

// Verifies: TRS-082.
#[tokio::test(flavor = "multi_thread")]
async fn an_active_stop_stays_in_force_over_a_restart() {
    let mut world = World::new().await;
    world.set_as(OWNER, nothing()).await.unwrap();
    world.module = module(&world.stub);
    world.force(
        "protection",
        "UPDATE trust.protection SET stop_at = now() - interval '400 days'",
    );
    let mut ctx = world.context();
    world.module.resume(&mut ctx).await.unwrap();
    assert_eq!(world.state(), "active");
}

// Verifies: TRS-085, TRS-057.
#[tokio::test(flavor = "multi_thread")]
async fn a_closing_lists_reports_and_ends_relations_and_the_stop_code() {
    let world = World::new().await;
    let active = world.trusted().await;
    let invited = world
        .invite(of(OTHER).plus(31), scope(PERSON, 5))
        .await
        .unwrap();
    assert_eq!(invited.state, TrustRelationState::Invited);
    assert_eq!(world.obligations(PERSON).await.len(), 0);
    world.pays(1, payment(PERSON, inside(OTHER)));
    let report = world.report(OWNER, request(TrustReportKind::Tricked, &[1]));
    let report = report.await.unwrap();
    let found = world.obligations(PERSON).await;
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].reference.as_ref().unwrap().to_string(),
        report.report_id.to_string()
    );
    assert_eq!(world.obligations(OTHER).await.len(), 0);
    world.force(
        "stop_code",
        "INSERT INTO trust.stop_code (party_id, code_mac, cause_id)
         SELECT party_id, sha256('c'), gen_random_uuid() FROM trust.protection LIMIT 1",
    );
    world.close(PERSON, 1).await;
    world.close(PERSON, 1).await;
    // A new intention finds nothing left to end.
    world.close(PERSON, 2).await;
    assert_eq!(
        world.ask("SELECT string_agg(ended_why, ' ' ORDER BY ended_why) FROM trust.trusted_person"),
        "declined resigned"
    );
    assert_eq!(
        world.ask("SELECT count(*) FROM trust.stop_code WHERE code_mac IS NOT NULL"),
        "0"
    );
    assert_eq!(active.state, TrustRelationState::Active);
    // The report stays open: closing ends no work on a fraud.
    assert_eq!(world.obligations(PERSON).await.len(), 1);
}

// Verifies: TRS-085, TRS-057.
#[tokio::test(flavor = "multi_thread")]
async fn a_kept_amount_is_in_the_way_of_the_receiver_without_naming_the_report() {
    let world = World::new().await;
    world.pays(1, payment(PERSON, inside(OTHER)));
    world
        .report(OWNER, request(TrustReportKind::Tricked, &[1]))
        .await
        .unwrap();
    world.force(
        "kept_amount",
        "INSERT INTO trust.kept_amount (cause_id, movement_id, report_id, approval_id, content,
             request, session_id, keep_window, keep_time, per_reporter, receiver_id, wallet_id,
             check_at)
         SELECT gen_random_uuid(), movement_id, report_id, gen_random_uuid(), 'c', 'r',
             gen_random_uuid(), 86400, 86400, 2, payee_id, wallet_id, now()
         FROM trust.report_payment",
    );
    let found = world.obligations(OTHER).await;
    assert_eq!(found.len(), 1);
    assert!(found[0].reference.is_none());
}
