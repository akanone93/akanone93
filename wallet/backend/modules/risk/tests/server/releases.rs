// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who can change what acts: trial, silent run, signatures, urgency and return.

use kit_contract::{Approval, Caller, Declared, Wire};
use risk::{
    Basis, RiskApi, RiskError, RiskOutcome, RuleVersion, StartSilentRunRequest, TrialRulesRequest,
    op,
};

use crate::world::{World, admitted, payment, resign, rule, signed};

const PAYEE: &str = "pty_01m8qedc00e008000000000009";

fn hold_large(id: &str) -> String {
    let when = r#"{"field":"amount","operator":"at_least","value":1000}"#;
    rule(id, when, r#""decision":"hold""#, 10)
}

fn refused(found: Result<(), kit_contract::Refusal<RiskError>>, wanted: RiskError) {
    let wanted = format!("{:?}", kit_contract::Refusal::<RiskError>::from(wanted));
    assert_eq!(format!("{:?}", found.unwrap_err()), wanted);
}

// Verifies: RSK-031, RSK-032. Example: RSK-031/a.
#[tokio::test]
async fn content_without_its_silent_run_or_its_signers_never_acts() {
    let world = World::new(&[]).await;
    let mut ctx = world.context();
    let release = signed(2, &[hold_large("large")], Basis::Tried);
    let found = world.module.adopt(&mut ctx, release.clone()).await;
    refused(found, RiskError::RulesNotReady);
    world.silent_passed(&release.rules);
    // Changed after it was tried.
    let mut changed = release.clone();
    changed.rules = format!("[{}]", hold_large("other"));
    resign(&mut changed);
    refused(
        world.module.adopt(&mut ctx, changed).await,
        RiskError::RulesNotReady,
    );
    // Activated by its author, by one person twice, or with a signature over other content.
    let mut own = release.clone();
    own.author = "stf_one".to_owned();
    resign(&mut own);
    let mut alone = release.clone();
    alone.signatures[1].staff = "stf_one".to_owned();
    resign(&mut alone);
    let mut stale = release.clone();
    stale.version = 3;
    for release in [own, alone, stale] {
        refused(
            world.module.adopt(&mut ctx, release).await,
            RiskError::RulesNotReady,
        );
    }
    assert_eq!(
        world.outcome(1, &payment(1, 5_000, PAYEE)).await,
        RiskOutcome::Allow
    );
    world.module.adopt(&mut ctx, release).await.unwrap();
    assert_eq!(
        world.outcome(2, &payment(2, 5_000, PAYEE)).await,
        RiskOutcome::Hold
    );
}

// Verifies: RSK-032.
#[tokio::test]
async fn the_database_refuses_a_release_by_its_author_or_without_a_silent_run() {
    let world = World::new(&[]).await;
    for (author, basis) in [
        ("stf_one", "urgent"),
        ("stf_x", "tried"),
        ("stf_x", "rollback"),
    ] {
        let statement = format!(
            "INSERT INTO risk.release (version, content_hash, rules, mandatory, author,
             first_signer, first_signature, second_signer, second_signature, basis, reason)
             VALUES (9, 'h', '[]', '[]', '{author}',
             'stf_one', 'a', 'stf_two', 'b', '{basis}', 'why')"
        );
        let cause = crate::world::CAUSE;
        let role = "SET LOCAL ROLE risk_write";
        let found = world
            .db
            .psql("postgres", &["BEGIN", cause, role, &statement, "COMMIT"]);
        assert!(found.is_err(), "{author} {basis}");
    }
}

// Verifies: RSK-034. Example: RSK-034/a.
#[tokio::test]
async fn a_return_to_earlier_content_needs_no_silent_run_and_new_content_does() {
    let world = World::new(&[]).await;
    world.release(2, &[hold_large("large")]).await;
    let mut ctx = world.context();
    let never = signed(3, &[hold_large("never")], Basis::Rollback);
    refused(
        world.module.adopt(&mut ctx, never).await,
        RiskError::RulesNotReady,
    );
    let back = signed(3, &[], Basis::Rollback);
    world.module.adopt(&mut ctx, back).await.unwrap();
    assert_eq!(
        world.outcome(1, &payment(1, 5_000, PAYEE)).await,
        RiskOutcome::Allow
    );
}

// Verifies: RSK-033.
#[tokio::test]
async fn an_urgent_rule_needs_a_reason_and_an_end() {
    let world = World::new(&[]).await;
    let mut ctx = world.context();
    let endless = signed(2, &[hold_large("now")], Basis::Urgent("attack".to_owned()));
    refused(
        world.module.adopt(&mut ctx, endless).await,
        RiskError::RulesNotReady,
    );
    let end = kit_ids::Clock::now(&kit_ids::SystemClock).unix_millis() + 3_600_000;
    let end = kit_ids::Instant::from_unix_millis(end).unwrap();
    let ending = hold_large("now").replace(
        r#""valid_from""#,
        &format!(r#""valid_until":"{end}","valid_from""#),
    );
    let silent = signed(
        2,
        std::slice::from_ref(&ending),
        Basis::Urgent(" ".to_owned()),
    );
    refused(
        world.module.adopt(&mut ctx, silent).await,
        RiskError::RulesNotReady,
    );
    let release = signed(2, &[ending], Basis::Urgent("attack".to_owned()));
    world.module.adopt(&mut ctx, release).await.unwrap();
    assert_eq!(
        world.outcome(1, &payment(1, 5_000, PAYEE)).await,
        RiskOutcome::Hold
    );
}

fn version() -> String {
    let id = kit_ids::ConfigVersionId::new(&kit_ids::SystemClock, &kit_ids::SeededRandom::new(1));
    format!(r#"{{"versionId":"{id}"}}"#)
}

fn request<T: Wire>() -> T {
    T::accept(serde_json::from_str(&version()).unwrap()).unwrap()
}

// Verifies: RSK-030, RSK-031, RSK-024, RSK-035.
#[tokio::test]
async fn a_trial_comes_before_the_silent_run_which_changes_no_answer() {
    let world = World::new(&[]).await;
    *world.around.version.lock().unwrap() = Some(RuleVersion {
        rules: format!("[{}]", hold_large("large")),
        mandatory: "[]".to_owned(),
        checked: true,
    });
    let staff = Caller::Staff;
    let approval: &[Approval] = &[Approval::Permission];
    let start = admitted::<op::StartSilentRun>(staff, 5, approval);
    let run: StartSilentRunRequest = request::<<op::StartSilentRun as Declared>::Request>();
    let mut ctx = world.context();
    let (module, start, run) = (&world.module, &start, &run);
    let early = ctx
        .transaction_boxed(kit_db::Cause::operation("risk.StartSilentRun"), |tx| {
            Box::pin(async move {
                let found = module.start_silent_run(tx, start, run.clone()).await;
                Ok::<_, kit_db::DbError>(found.is_err())
            })
        })
        .await
        .unwrap();
    assert!(early, "a silent run without a trial");
    let trial = admitted::<op::TrialRules>(staff, 6, approval);
    let asked: TrialRulesRequest = request::<<op::TrialRules as Declared>::Request>();
    let found = world
        .module
        .trial_rules(&mut ctx, &trial, asked)
        .await
        .unwrap();
    assert!(found.reference_data);
    assert_eq!((found.rules[0].affected, found.rules[0].held), (1, 1));
    let ready = ctx
        .transaction_boxed(kit_db::Cause::operation("risk.StartSilentRun"), |tx| {
            Box::pin(async move {
                let found = module.start_silent_run(tx, start, run.clone()).await;
                Ok::<_, kit_db::DbError>(found.unwrap().ready_at)
            })
        })
        .await
        .unwrap();
    assert!(ready.unix_millis() > kit_ids::Clock::now(&kit_ids::SystemClock).unix_millis());
    let rules = format!("[{}]", hold_large("large"));
    let early = world.module.ready_to_sign(&mut ctx, &rules).await;
    refused(early, RiskError::RulesNotReady);
    world.module.reload(&mut ctx).await.unwrap();
    assert_eq!(
        world.outcome(1, &payment(1, 5_000, PAYEE)).await,
        RiskOutcome::Allow
    );
    let seen = world
        .db
        .ask("SELECT cardinality(silent) FROM risk.decision");
    assert_eq!(seen, "1");
    world.tamper(
        "UPDATE risk.silent_run SET started_at = started_at - interval '8 days',
         ready_at = transaction_timestamp() - interval '1 minute'",
    );
    world.module.ready_to_sign(&mut ctx, &rules).await.unwrap();
    world.module.keep_up(&mut ctx).await.unwrap();
    let trials = world.around.trials.lock().unwrap().clone();
    assert_eq!(trials.last().unwrap(), r#"silent:{"large":1}"#);
    assert!(world.around.surged.lock().unwrap().is_empty());
    let large = signed(2, &[hold_large("large")], Basis::Tried);
    world.module.adopt(&mut ctx, large).await.unwrap();
    assert_eq!(
        world.outcome(2, &payment(2, 5_000, PAYEE)).await,
        RiskOutcome::Hold
    );
    world.module.keep_up(&mut ctx).await.unwrap();
    assert_eq!(*world.around.surged.lock().unwrap(), ["large"]);
}

// Verifies: RSK-030.
#[tokio::test]
async fn a_trial_reads_every_stored_act_once_page_by_page() {
    let world = World::new(&[]).await;
    *world.around.version.lock().unwrap() = Some(RuleVersion {
        rules: format!("[{}]", hold_large("large")),
        mandatory: "[]".to_owned(),
        checked: true,
    });
    world.around.settings.lock().unwrap().upkeep_batch = 2;
    // The times of the database are more precise than those of the module.
    world.tamper(
        "INSERT INTO risk.decision (id, kind, subject, decision, reason_code, record, facts, at)
         SELECT gen_random_uuid(), 'payment', 'mov_' || n, 'allow', 'NONE', '{}',
         '{\"kind\":\"payment\",\"type\":\"transfer\",\"amount\":20000}',
         CASE WHEN n = 0 THEN now() - interval '31 days'
         ELSE now() - n * interval '1 hour' END
         FROM generate_series(0, 5) AS n",
    );
    let trial = admitted::<op::TrialRules>(Caller::Staff, 6, &[Approval::Permission]);
    let asked: TrialRulesRequest = request::<<op::TrialRules as Declared>::Request>();
    let mut ctx = world.context();
    let found = world.module.trial_rules(&mut ctx, &trial, asked).await;
    let found = found.unwrap();
    assert!(!found.reference_data);
    assert_eq!(found.rules[0].affected, 5);
}
