// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The invariants of testing.md §5.3 that the native mode can break, read from the tables with
//! the SQL of this test. The ledger is read through named sets, so that a double can answer in
//! its place (the check of the check).

use std::collections::BTreeMap;

use kit_ids::MovementId;
use moneymodel::Model;

use crate::world::{OFFSET_MS, World};

/// What a faulty ledger would answer: each replaces one or two of the named sets.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) enum Double {
    #[default]
    Honest,
    LostFee,
    BookedTwice,
    HoldNotFreed,
    UnderFloor,
    RefundAbovePayment,
}

impl Double {
    /// The sets `journals`, `lines` and `balances`, honest or not.
    fn sets(self) -> String {
        let mut journals = "SELECT id, movement_id FROM ledger.journal".to_owned();
        let mut lines =
            "SELECT journal_id, account_id, side, amount, currency FROM ledger.line".to_owned();
        let mut balances =
            "SELECT account_id, held, booked_debit, booked_credit FROM ledger.balance".to_owned();
        // A completed movement and its journal.
        let done = "(SELECT m.id, m.received, j.id AS journal, s.account_id AS source, \
                     d.account_id AS destination FROM movement.movement m \
                     JOIN ledger.journal j ON j.movement_id = m.id \
                     JOIN wallet.wallet s ON s.id = m.source \
                     JOIN wallet.wallet d ON d.id = m.destination \
                     WHERE m.state = 'completed' AND m.fee > 0 ORDER BY m.created_ms, m.id LIMIT 1) AS p";
        let wallet = "(SELECT account_id AS id FROM wallet.wallet ORDER BY number LIMIT 1)";
        let bank = "(SELECT id FROM ledger.account WHERE code = '1000')";
        let made = "'00000000-0000-4000-8000-000000000001'::uuid";
        let pair = |journal: &str, from: &str, to: &str, units: &str, of: &str| {
            format!(
                " UNION ALL SELECT {journal}, {from}, 'debit', {units}, 'ETB' {of} \
                 UNION ALL SELECT {journal}, {to}, 'credit', {units}, 'ETB' {of}"
            )
        };
        match self {
            Self::Honest => {}
            Self::LostFee => lines.push_str(&format!(
                " WHERE (journal_id, account_id) IS DISTINCT FROM (SELECT p.journal, a.id \
                 FROM {done}, ledger.account a WHERE a.code = '4000')"
            )),
            Self::BookedTwice => {
                journals.push_str(&format!(" UNION ALL SELECT {made}, p.id FROM {done}"));
                lines.push_str(&format!(
                    " UNION ALL SELECT {made}, l.account_id, l.side, l.amount, l.currency \
                     FROM ledger.line l, {done} WHERE l.journal_id = p.journal"
                ));
            }
            Self::HoldNotFreed => {
                balances = format!(
                    "SELECT account_id, held + CASE WHEN account_id = {wallet} THEN 100 ELSE 0 END \
                     AS held, booked_debit, booked_credit FROM ledger.balance"
                );
            }
            Self::UnderFloor => {
                journals.push_str(&format!(" UNION ALL SELECT {made}, {made}"));
                lines.push_str(&pair(made, wallet, bank, "1000000000", ""));
            }
            Self::RefundAbovePayment => {
                journals.push_str(&format!(" UNION ALL SELECT {made}, p.id FROM {done}"));
                lines.push_str(&pair(
                    made,
                    "p.destination",
                    "p.source",
                    "p.received + 1",
                    &format!("FROM {done}"),
                ));
            }
        }
        format!("journals AS ({journals}), lines AS ({lines}), balances AS ({balances})")
    }
}

/// Each query gives one row of text for each broken rule.
fn rules() -> Vec<String> {
    let signed = "sum(CASE l.side WHEN a.normal_side THEN l.amount ELSE -l.amount END)";
    let held = "SELECT account_id, sum(amount - captured - released) AS held FROM ledger.hold \
                WHERE state = 'active' GROUP BY account_id";
    let net = format!(
        "SELECT a.id, coalesce({signed}, 0) AS net FROM ledger.account a \
         LEFT JOIN lines l ON l.account_id = a.id GROUP BY a.id"
    );
    let of_movement = "SELECT m.id, a.code, w.role, l.side, sum(l.amount) AS units \
        FROM movement.movement m JOIN journals j ON j.movement_id = m.id \
        JOIN lines l ON l.journal_id = j.id JOIN ledger.account a ON a.id = l.account_id \
        LEFT JOIN LATERAL (SELECT CASE WHEN x.id = m.source THEN 'source' ELSE 'destination' END \
        AS role FROM wallet.wallet x WHERE x.account_id = a.id AND x.id IN (m.source, m.destination)) w \
        ON true GROUP BY m.id, a.code, w.role, l.side";
    let line = |what: &str| {
        format!("coalesce((SELECT sum(units) FROM parts p WHERE p.id = m.id AND {what}), 0)")
    };
    vec![
        "SELECT 'N-01 sum of all accounts ' || currency FROM lines GROUP BY currency \
         HAVING sum(CASE side WHEN 'debit' THEN amount ELSE -amount END) <> 0"
            .to_owned(),
        format!(
            "SELECT 'N-02 below zero ' || a.code FROM ({net}) n JOIN ledger.account a USING (id) \
             JOIN balances b ON b.account_id = n.id \
             WHERE a.policy = 'no_overdraft' AND n.net - b.held < 0"
        ),
        format!(
            "SELECT 'N-03 held ' || b.account_id FROM balances b LEFT JOIN ({held}) h \
             USING (account_id) WHERE b.held <> coalesce(h.held, 0)"
        ),
        "SELECT 'N-03 balance differs from lines ' || a.code FROM ledger.account a \
         JOIN balances b ON b.account_id = a.id WHERE NOT a.busy AND \
         b.booked_debit - b.booked_credit <> coalesce((SELECT sum(CASE side WHEN 'debit' THEN amount \
         ELSE -amount END) FROM lines l WHERE l.account_id = a.id), 0)"
            .to_owned(),
        "SELECT 'N-04 two movements for one key' FROM movement.movement \
         GROUP BY principal, idempotency_key HAVING count(*) > 1"
            .to_owned(),
        "SELECT 'N-05 change of state ' || coalesce(t.from_state, '-') || ' ' || t.to_state \
         FROM (SELECT *, lag(to_state) OVER (PARTITION BY movement_id ORDER BY seq) AS before \
         FROM movement.transition) t WHERE t.from_state IS DISTINCT FROM t.before \
         OR (t.before IS NULL AND t.to_state <> 'received') OR (t.before IS NOT NULL AND \
         (t.before, t.to_state) NOT IN (('received','checking'), ('checking','awaiting_approval'), \
         ('checking','held'), ('checking','refused'), ('checking','authorised'), \
         ('awaiting_approval','checking'), ('awaiting_approval','cancelled'), \
         ('awaiting_approval','expired'), ('authorised','completed')))"
            .to_owned(),
        "SELECT 'N-05 state differs from last change' FROM movement.movement m WHERE m.state \
         IS DISTINCT FROM (SELECT to_state FROM movement.transition t WHERE t.movement_id = m.id \
         ORDER BY seq DESC LIMIT 1) OR m.state IN ('received', 'checking', 'authorised')"
            .to_owned(),
        format!(
            "SELECT 'N-06 counter ' || coalesce(c.party, s.party) || ' counted ' || \
             coalesce(c.used, 0) || ' history ' || coalesce(s.used, 0) FROM \
             (SELECT scope_value AS party, (extract(epoch FROM period_end) * 1000)::bigint AS ends, \
             used, reserved FROM pricing.counters WHERE measure = 'amount' AND scope = 'party') c \
             FULL JOIN (SELECT party, (floor((created_ms + {OFFSET_MS}) / 86400000.0)::bigint + 1) \
             * 86400000 - {OFFSET_MS} AS ends, sum(amount) AS used FROM movement.movement \
             WHERE state = 'completed' GROUP BY 1, 2) s ON s.party = c.party AND s.ends = c.ends \
             WHERE coalesce(c.used, 0) <> coalesce(s.used, 0) OR coalesce(c.reserved, 0) <> 0"
        ),
        "SELECT 'N-07 journals of ' || m.state || ': ' || count(j.id) FROM movement.movement m \
         LEFT JOIN journals j ON j.movement_id = m.id GROUP BY m.id, m.state \
         HAVING count(j.id) <> CASE m.state WHEN 'completed' THEN 1 ELSE 0 END"
            .to_owned(),
        "SELECT 'N-08 more back than was received' FROM movement.movement m \
         JOIN wallet.wallet d ON d.id = m.destination JOIN journals j ON j.movement_id = m.id \
         JOIN lines l ON l.journal_id = j.id AND l.account_id = d.account_id \
         GROUP BY m.id, m.received HAVING sum(l.amount) FILTER (WHERE l.side = 'debit') > m.received"
            .to_owned(),
        format!(
            "WITH parts AS ({of_movement}) SELECT 'N-09 journal differs from quote' \
             FROM movement.movement m JOIN movement.quote q ON q.id = m.quote_id \
             WHERE (m.fee, m.tax, m.amount, m.total, m.received) IS DISTINCT FROM \
             (q.fee, q.tax, q.amount, q.total, q.received) OR (m.state = 'completed' AND (\
             {} <> m.fee OR {} <> m.tax OR {} <> m.total OR {} <> m.received))",
            line("p.code = '4000' AND p.side = 'credit'"),
            line("p.code = '2500.service' AND p.side = 'credit'"),
            line("p.role = 'source' AND p.side = 'debit'"),
            line("p.role = 'destination' AND p.side = 'credit'"),
        ),
        format!(
            "SELECT 'N-10 money in transit ' || a.code FROM ({net}) n JOIN ledger.account a \
             USING (id) WHERE n.net <> 0 AND a.code NOT IN ('1000', '4000', '2500.service') \
             AND NOT EXISTS (SELECT FROM wallet.wallet w WHERE w.account_id = a.id)"
        ),
        "SELECT 'N-15 proof of a completed movement' FROM movement.movement m WHERE \
         m.state = 'completed' AND (SELECT count(*) FROM movement.transition t JOIN kit.causes c \
         ON c.id = t.cause_id WHERE t.movement_id = m.id AND t.to_state = 'completed' \
         AND c.proof_class = 'person' AND c.proof_hash = m.approval_hash) <> 1"
            .to_owned(),
        "SELECT 'N-18 row without cause' FROM (SELECT cause_id FROM movement.movement UNION ALL \
         SELECT cause_id FROM movement.transition UNION ALL SELECT cause_id FROM ledger.line \
         UNION ALL SELECT cause_id FROM ledger.journal) r \
         WHERE NOT EXISTS (SELECT FROM kit.causes c WHERE c.id = r.cause_id)"
            .to_owned(),
        "SELECT 'N-20 limit record of ' || m.state || ' is ' || coalesce(r.state, 'absent') \
         FROM movement.movement m LEFT JOIN pricing.reservations r ON r.movement_id = m.id \
         WHERE CASE WHEN m.state = 'completed' THEN r.state IS DISTINCT FROM 'confirmed' \
         ELSE r.state IN ('reserved', 'confirmed') END"
            .to_owned(),
    ]
}

/// The broken invariants of the tables as this double of the ledger shows them.
pub(crate) fn invariants(world: &World, double: Double) -> Vec<String> {
    let sets = double.sets();
    let mut found = Vec::new();
    for rule in rules() {
        let (more, query) = match rule.strip_prefix("WITH ") {
            Some(rest) => {
                let at = rest.find(") SELECT ").unwrap();
                (format!(", {}", &rest[..=at]), rest[at + 2..].to_owned())
            }
            None => (String::new(), rule),
        };
        let answer = world.db.ask(&format!(
            "WITH {sets}{more} SELECT string_agg(v, ';') FROM (SELECT v FROM ({query}) AS q(v) LIMIT 5) t"
        ));
        found.extend(
            answer
                .split(';')
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
        );
    }
    found
}

/// N-12: one event for each change into a state that has one (movement.md §7), in order.
fn events(world: &World) -> Vec<String> {
    let changes = world.db.ask(
        "SELECT string_agg(encode(uuid_send(movement_id), 'hex') || ' ' || to_state, ';' \
         ORDER BY movement_id, seq) FROM movement.transition WHERE to_state IN \
         ('completed', 'refused', 'awaiting_approval', 'cancelled', 'expired')",
    );
    let mut wanted: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for change in changes.split(';').filter(|c| !c.is_empty()) {
        let (id, to) = change.split_once(' ').unwrap();
        let id = u128::from_str_radix(id, 16).unwrap().to_be_bytes();
        let kind = if to == "awaiting_approval" {
            "awaitingApproval"
        } else {
            to
        };
        let id = MovementId::from_bytes(id).unwrap().to_string();
        wanted
            .entry(id)
            .or_default()
            .push(format!("movement.{kind}.v1"));
    }
    let sent = world.db.ask(
        "SELECT string_agg(subject || ' ' || kind, ';' ORDER BY subject, sequence) \
         FROM movement.kit_outbox",
    );
    let mut got: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for event in sent.split(';').filter(|e| !e.is_empty()) {
        let (subject, kind) = event.split_once(' ').unwrap();
        got.entry(subject.to_owned())
            .or_default()
            .push(kind.to_owned());
    }
    if wanted == got {
        Vec::new()
    } else {
        let first = wanted.iter().find(|(k, v)| got.get(*k) != Some(v));
        vec![format!(
            "N-12 events differ: {} subjects wanted, {} got, first {first:?}, got {:?}",
            wanted.len(),
            got.len(),
            first.and_then(|(k, _)| got.get(k))
        )]
    }
}

/// The money of the model against the money of the tables.
fn balances(world: &World, model: &Model) -> Vec<String> {
    let of = |account: &str| -> i64 {
        world
            .db
            .ask(&format!(
                "SELECT coalesce(sum(CASE l.side WHEN a.normal_side THEN l.amount ELSE -l.amount END), 0) \
                 FROM ledger.account a LEFT JOIN ledger.line l ON l.account_id = a.id WHERE {account}"
            ))
            .parse()
            .unwrap()
    };
    let mut found = Vec::new();
    for (name, account, expected) in [
        ("fees", "4000", model.fees),
        ("taxes", "2500.service", model.taxes),
        ("bank", "1000", model.funded),
    ] {
        let real = of(&format!("a.code = '{account}'"));
        if real != expected {
            found.push(format!("model: {name} {expected}, ledger {real}"));
        }
    }
    let all = world.db.ask(
        "SELECT string_agg(encode(uuid_send(w.id), 'hex') || ' ' || coalesce((SELECT sum(CASE l.side \
         WHEN 'credit' THEN l.amount ELSE -l.amount END) FROM ledger.line l \
         WHERE l.account_id = w.account_id), 0), ';') FROM wallet.wallet w",
    );
    for one in all.split(';') {
        let (id, real) = one.split_once(' ').unwrap();
        let id = u128::from_str_radix(id, 16).unwrap().to_be_bytes();
        let at = world
            .purse
            .iter()
            .position(|(w, _)| w.to_bytes() == id)
            .unwrap();
        if model.balances[at].to_string() != real {
            found.push(format!(
                "model: wallet {at} has {}, ledger {real}",
                model.balances[at]
            ));
        }
    }
    found
}

/// N-14: the proof of the ledger itself.
async fn proof(world: &World) -> Vec<String> {
    let mut ctx = world.context();
    let started = ctx
        .transaction(kit_db::Cause::operation("ledger.RunProof"), async |tx| {
            world
                .ledger
                .start_proof(tx, ledger::LedgerProofKind::Full, None)
                .await
        })
        .await;
    let number = started.unwrap();
    let done = world.ledger.check_proof(&mut ctx, number).await.unwrap();
    if done.differences.is_empty() {
        Vec::new()
    } else {
        vec![format!("N-14 {:?} {:?}", done.result, done.differences)]
    }
}

pub(crate) async fn all(world: &World, model: &Model) -> Vec<String> {
    let mut found = invariants(world, Double::Honest);
    found.extend(events(world));
    found.extend(balances(world, model));
    found.extend(proof(world).await);
    found
}
