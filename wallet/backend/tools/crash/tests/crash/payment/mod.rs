// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The flow of a payment under test: its world, the invariants of §5.3 that it touches, and its
//! runs. Those that it does not touch are N-08, N-10, N-11, N-13, N-15 to N-17, N-19 and N-20.

pub(crate) mod child;

use kit_db::Cause;
use ledger::LedgerProofKind;

use crate::judge::{Run, Service};
use crate::sweep::{Ask, Spread, Stage, Subject, sweep};
use crate::world::{Person, World};

/// What must hold at every moment.
const ALWAYS: &str = "SELECT string_agg(what, '; ') FROM (
SELECT 'the accounts do not sum to zero (N-01)' AS what FROM ledger.line
    GROUP BY currency
    HAVING sum(CASE WHEN side = 'debit' THEN amount ELSE -amount END) <> 0
UNION ALL SELECT 'an available balance below zero (N-02)' FROM ledger.balance
    WHERE lowest >= 0 AND CASE normal_side WHEN 'debit' THEN booked_debit - booked_credit
        ELSE booked_credit - booked_debit END - held < 0
UNION ALL SELECT 'held differs from the holds (N-03)' FROM ledger.balance AS b
    WHERE b.held <> (SELECT coalesce(sum(h.amount - h.captured - h.released), 0)
        FROM ledger.hold AS h WHERE h.account_id = b.account_id)
UNION ALL SELECT 'one key, two movements (N-04)' FROM movement.movement
    GROUP BY principal, idempotency_key HAVING count(*) > 1
UNION ALL SELECT 'a limit counter differs from the history (N-06)' FROM pricing.counters AS c
    WHERE (c.used, c.reserved) <> (
        SELECT coalesce(sum(e.amount) FILTER (WHERE r.state = 'confirmed'), 0),
            coalesce(sum(e.amount) FILTER (WHERE r.state = 'reserved'), 0)
        FROM pricing.entries AS e JOIN pricing.reservations AS r USING (movement_id)
        WHERE e.counter_id = c.id)
UNION ALL SELECT 'journals do not fit the state (N-07)' FROM movement.movement AS m
    WHERE (m.state = 'completed') <>
        ((SELECT count(*) FROM ledger.journal AS j WHERE j.movement_id = m.id) = 1)
UNION ALL SELECT 'fee or tax are not those of the movement (N-09)'
    FROM movement.movement AS m CROSS JOIN LATERAL (
        SELECT coalesce(sum(l.amount) FILTER (WHERE a.code = '4000'), 0) AS fee,
            coalesce(sum(l.amount) FILTER (WHERE a.code LIKE '2500%'), 0) AS tax
        FROM ledger.journal AS j JOIN ledger.line AS l ON l.journal_id = j.id
        JOIN ledger.account AS a ON a.id = l.account_id WHERE j.movement_id = m.id) AS booked
    WHERE m.state = 'completed' AND (booked.fee, booked.tax) <> (m.fee, m.tax)
UNION ALL SELECT 'not one event for each end (N-12)' WHERE
    (SELECT count(*) FROM movement.kit_outbox) <> (SELECT count(*) FROM movement.movement
        WHERE state IN ('completed', 'refused', 'cancelled', 'expired'))
) AS found";

/// Everything that a payment leaves, without IDs and times. The quote is not in it: a client
/// that was stopped before it had one asks again.
const LEFT: &str = "SELECT concat_ws(' | ',
    (SELECT string_agg(concat_ws(' ', movement_type, state, reason, amount, received, total,
        fee, tax), ',') FROM movement.movement),
    (SELECT string_agg(concat_ws('>', from_state, to_state), ',' ORDER BY seq)
        FROM movement.transition),
    (SELECT string_agg(concat_ws(' ', a.code, l.side, l.amount), ','
            ORDER BY a.code, l.side, l.amount)
        FROM ledger.journal AS j JOIN ledger.line AS l ON l.journal_id = j.id
        JOIN ledger.account AS a ON a.id = l.account_id),
    (SELECT string_agg(concat_ws(' ', booked_debit, booked_credit, held), ','
        ORDER BY booked_debit, booked_credit, held) FROM ledger.balance),
    (SELECT string_agg(concat_ws(' ', state, sent, received), ',') FROM pricing.reservations),
    (SELECT string_agg(concat_ws(' ', limit_code, used, reserved), ',' ORDER BY limit_code)
        FROM pricing.counters),
    'holds ' || (SELECT count(*) FROM ledger.hold),
    'events ' || (SELECT count(*) FROM movement.kit_outbox),
    (SELECT string_agg(DISTINCT c.proof_class, ',') FROM kit.causes AS c
        JOIN movement.transition AS t ON t.cause_id = c.id),
    (SELECT string_agg(concat_ws(' ', relation, added, changed, removed), ',' ORDER BY relation)
        FROM (SELECT relation, sum(added) AS added, sum(changed) AS changed,
                sum(removed) AS removed FROM kit.changes
            WHERE relation ~ '^(ledger|movement|pricing|wallet)[.]'
                AND relation !~ '(quote|request)'
            GROUP BY relation) AS audit))";

struct Payments {
    upstream: u16,
}

struct Paying {
    world: World,
    ask: Ask,
    name: String,
    alice: Person,
    bob: Person,
}

impl Stage for Paying {
    fn orders(&self, start: usize, said: Option<&str>) -> (&'static str, String) {
        let base = std::env::var("WALLET_DB_CONTAINER");
        let base = base.unwrap_or_else(|_| "wallet-testdb".to_owned());
        let person = |p: &Person| format!("{},{},{},{}", p.party, p.wallet, p.session, p.device);
        let words = format!(
            "{base}-{} {} {} {} {start} {}",
            std::process::id(),
            self.name,
            person(&self.alice),
            person(&self.bob),
            said.unwrap_or("-"),
        );
        ("payment", words)
    }

    fn settle(&self) {
        self.ask.settle();
    }

    fn wrong(&self, _: &Run) -> Vec<String> {
        let found = self.ask.ask(ALWAYS);
        if found.is_empty() {
            Vec::new()
        } else {
            vec![found]
        }
    }

    fn outcome(&self, _: &Run) -> String {
        // The proof runs on a connection of the parent's own, past the proxy (N-14).
        let proof = self.prove();
        format!("{} | proof {proof}", self.ask.ask(LEFT))
    }
}

impl Paying {
    fn prove(&self) -> String {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let database = self.world.db.open();
            let mut context = kit_testdb::context(&database, "ledger");
            let ledger = &self.world.ledger;
            let number = context
                .transaction(Cause::operation("ledger.RunProof"), async |tx| {
                    ledger
                        .start_proof(tx, LedgerProofKind::Full, None, None)
                        .await
                })
                .await
                .unwrap();
            let proof = ledger.check_proof(&mut context, number).await.unwrap();
            format!("{:?} {}", proof.result, proof.differences.len())
        })
    }
}

impl Subject for Payments {
    fn stage(&self, runtime: &tokio::runtime::Runtime) -> Box<dyn Stage> {
        let (world, alice, bob) = runtime.block_on(async {
            let world = World::new().await;
            let alice = world.person(10_000).await;
            let bob = world.person(0).await;
            (world, alice, bob)
        });
        let name = world.db.ask("SELECT current_database()").trim().to_owned();
        Box::new(Paying {
            ask: Ask::new(self.upstream, &name),
            world,
            name,
            alice,
            bob,
        })
    }

    fn upstream(&self) -> u16 {
        self.upstream
    }

    fn commits(&self) -> bool {
        true
    }

    fn services(&self) -> &'static [Service] {
        // The payment between two wallets asks neither guard nor connector, key or PIN service.
        &[Service::Database]
    }
}

fn pays(how: Spread, every: bool) {
    let upstream = crate::sweep::server_port();
    let report = sweep(&Payments { upstream }, how);
    assert!(report.findings.is_empty(), "{}", report.findings.join("\n"));
    assert!(report.boundaries >= 12, "{}", report.boundaries);
    // Every boundary that a run has reached, also one that only a recovery has, is stopped at.
    if every {
        let missed: Vec<_> = report.reached.difference(&report.stopped).collect();
        assert!(missed.is_empty(), "no run of {missed:?}");
    }
    println!(
        "payment: {} boundaries, {} runs",
        report.boundaries, report.runs
    );
}

// Verifies: VER-051, VER-053.
#[test]
fn a_payment_survives_stops_and_the_loss_of_the_database() {
    let spread = Spread {
        single: 3,
        lost: 5,
        second: 9,
        first_only: false,
    };
    pays(spread, false);
}

// Verifies: VER-051, VER-052, VER-053.
#[test]
#[ignore = "the full run: every boundary, every loss, every second stop"]
fn full_payment() {
    pays(Spread::FULL, true);
}
