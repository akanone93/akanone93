// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the roles of the module may execute and write, read from the catalog. A function or a
//! table that is new stands here with a word on it, or this test fails.

use crate::world::World;

#[tokio::test]
async fn every_function_and_table_of_the_roles_has_a_word() {
    let world = World::empty().await;
    let functions = world.one(
        "SELECT DISTINCT n.nspname || '.' || p.proname FROM pg_proc p
         JOIN pg_namespace n ON n.oid = p.pronamespace, pg_roles r
         WHERE r.rolname LIKE 'business\\_%'
         AND n.nspname NOT IN ('pg_catalog', 'information_schema')
         AND has_schema_privilege(r.oid, n.oid, 'USAGE')
         AND has_function_privilege(r.oid, p.oid, 'EXECUTE') ORDER BY 1",
    );
    let tables = world.one(
        "SELECT DISTINCT n.nspname || '.' || c.relname FROM pg_class c
         JOIN pg_namespace n ON n.oid = c.relnamespace, pg_roles r
         WHERE r.rolname LIKE 'business\\_%' AND c.relkind IN ('r', 'p', 'v', 'm', 'f')
         AND n.nspname NOT IN ('pg_catalog', 'information_schema')
         AND has_schema_privilege(r.oid, n.oid, 'USAGE')
         AND (has_table_privilege(r.oid, c.oid, 'DELETE, TRUNCATE')
             OR has_any_column_privilege(r.oid, c.oid, 'INSERT, UPDATE')) ORDER BY 1",
    );
    compare("function", &functions, FUNCTIONS);
    compare("table", &tables, TABLES);
}

fn compare(what: &str, found: &str, said: &[(&str, &str)]) {
    let found: Vec<&str> = found.lines().map(str::trim).collect();
    let new: Vec<&&str> = found
        .iter()
        .filter(|name| !said.iter().any(|(known, _)| known == *name))
        .collect();
    assert!(new.is_empty(), "{what} without a word: {new:?}");
    let gone: Vec<&str> = said
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| !found.contains(name))
        .collect();
    assert!(gone.is_empty(), "{what} no longer there: {gone:?}");
}

const FUNCTIONS: &[(&str, &str)] = &[
    (
        "business.confirm_mandate",
        "mandates: a second person, or the sole owner with a wait",
    ),
    (
        "business.end_upload",
        "mandates: the company or the payer ends it",
    ),
    ("business.get_mandate", "mandates: one of the company"),
    (
        "business.list_mandates",
        "mandates: of the company, or confirmed ones of the payer",
    ),
    (
        "business.mandate_hindrance",
        "mandates: why one cannot be uploaded",
    ),
    (
        "business.mandate_told",
        "mandates: the payer was told, once",
    ),
    (
        "business.mandates_due",
        "mandates: those that wait for the job",
    ),
    (
        "business.settle_mandate",
        "mandates: the answer of the payer, only after the wait",
    ),
    (
        "business.upload_mandate",
        "mandates: a proposal, once for each reference",
    ),
    (
        "business.debit_settled",
        "a settlement: only of what was sent, once, its reserve fixed",
    ),
    (
        "business.debit_returned",
        "a return: once, of a settled debit",
    ),
    ("business.debit_held", "a reserve: the mark that it stands"),
    (
        "business.debit_booked",
        "a return: booked once, never above what came back",
    ),
    (
        "business.debit_released",
        "a reserve: ends only after its day or with its return",
    ),
    ("business.debit_watch", "reads only"),
    (
        "business.begin_debit",
        "a debit: one hand-over, on its day, with its mandate and notice",
    ),
    (
        "business.begin_debits",
        "a file: begins only on its day with a released order",
    ),
    ("business.debit_announced", "a debit: told today, once"),
    ("business.debit_content", "reads only"),
    ("business.debit_files", "reads only"),
    (
        "business.debit_result",
        "a debit: only what was sent, a final state never changes",
    ),
    ("business.debit_work", "reads only"),
    ("business.end_mandate", "a mandate: it can only end"),
    (
        "business.put_debit_lines",
        "a debit: only with an open line of a collection and a mandate",
    ),
    (
        "business.put_mandate",
        "a mandate: fixed, of an active company; the module says who gave it",
    ),
    ("business.attention", "reads only"),
    ("business.closure_facts", "reads only"),
    ("business.collection_json", "reads only"),
    ("business.details_differ", "reads only"),
    ("business.get_order", "reads only"),
    ("business.invoice_json", "reads only"),
    ("business.list_orders", "reads only"),
    ("business.list_suppliers", "reads only"),
    ("business.list_waiting", "reads only"),
    ("business.money", "reads only"),
    ("business.order_end", "reads only"),
    ("business.order_facts", "reads only"),
    ("business.pending", "reads only"),
    ("business.requirement", "reads only"),
    ("business.supplier_of", "reads only"),
    ("business.today", "reads only"),
    ("business.try_rules", "reads only"),
    ("business.utc", "reads only"),
    (
        "business.take_key",
        "a key and its first answer: the database cannot know the caller of the key",
    ),
    (
        "business.keep_answer",
        "a key and its first answer: the database cannot know the caller of the key",
    ),
    (
        "business.suspend_member",
        "users and account, checked against the members here",
    ),
    (
        "business.give_up",
        "users and account, checked against the members here",
    ),
    (
        "business.propose",
        "users and account, checked against the members here",
    ),
    (
        "business.decide_change",
        "users and account, checked against the members here",
    ),
    (
        "business.withdraw_change",
        "users and account, checked against the members here",
    ),
    (
        "business.accept_invitation",
        "users and account, checked against the members here",
    ),
    (
        "business.confirm_users",
        "users and account, checked against the members here",
    ),
    (
        "business.tighten",
        "users and account, checked against the members here",
    ),
    (
        "business.member_for",
        "users and account, checked against the members here",
    ),
    (
        "business.expire_invitations",
        "lowers access or ends what has lapsed",
    ),
    (
        "business.review_run",
        "lowers access or ends what has lapsed",
    ),
    (
        "business.relation_ended",
        "lowers access or ends what has lapsed",
    ),
    (
        "business.take_ended",
        "lowers access or ends what has lapsed",
    ),
    ("business.untaken", "lowers access or ends what has lapsed"),
    (
        "business.task_done",
        "lowers access or ends what has lapsed",
    ),
    (
        "business.create_account",
        "told by another part, which the database cannot check",
    ),
    (
        "business.add_wallet",
        "told by another part, which the database cannot check",
    ),
    (
        "business.set_relations",
        "told by another part, which the database cannot check",
    ),
    (
        "business.party_changed",
        "told by another part, which the database cannot check",
    ),
    (
        "business.apply_due",
        "told by another part, which the database cannot check",
    ),
    (
        "business.change_owners",
        "told by another part, which the database cannot check",
    ),
    (
        "business.close_account",
        "told by another part, which the database cannot check",
    ),
    (
        "business.start_closure",
        "told by another part, which the database cannot check",
    ),
    (
        "business.record_action",
        "told by another part, which the database cannot check",
    ),
    (
        "business.keep_proof",
        "told by another part, which the database cannot check",
    ),
    (
        "business.reset_administrator",
        "staff: two persons, no right given",
    ),
    ("business.set_status", "staff: two persons, no right given"),
    (
        "business.create_order",
        "an order: votes, content and state are held by guards",
    ),
    (
        "business.send_order",
        "an order: votes, content and state are held by guards",
    ),
    (
        "business.change_order",
        "an order: votes, content and state are held by guards",
    ),
    (
        "business.cast_vote",
        "an order: votes, content and state are held by guards",
    ),
    (
        "business.withdraw_order",
        "an order: votes, content and state are held by guards",
    ),
    (
        "business.add_comment",
        "an order: votes, content and state are held by guards",
    ),
    (
        "business.start_release",
        "an order: votes, content and state are held by guards",
    ),
    (
        "business.released",
        "an order: votes, content and state are held by guards",
    ),
    (
        "business.handed",
        "an order: votes, content and state are held by guards",
    ),
    (
        "business.finish_order",
        "an order: votes, content and state are held by guards",
    ),
    (
        "business.expire_orders",
        "an order: votes, content and state are held by guards",
    ),
    (
        "business.remind_orders",
        "an order: votes, content and state are held by guards",
    ),
    (
        "business.take_notices",
        "an order: votes, content and state are held by guards",
    ),
    (
        "business.put_supplier",
        "suppliers: a user with the right, a second person",
    ),
    (
        "business.confirm_supplier",
        "suppliers: a user with the right, a second person",
    ),
    (
        "business.remove_supplier",
        "suppliers: a user with the right, a second person",
    ),
    (
        "business.activate_suppliers",
        "suppliers: a user with the right, a second person",
    ),
    (
        "business.take_part",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.make_file",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.drop_upload",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.reject_file",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.put_lines",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.price_file",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.leave_out",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.correct_line",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.submit_file",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.return_file",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.uncovered_file",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.begin_send",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.line_result",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.refuse_file",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.schedule_file",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.stop_file",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.finish_file",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.copy_file",
        "a file: fixed once sent, sent only with a released order",
    ),
    (
        "business.create_invoice",
        "billing: sums follow the payments and credit notes",
    ),
    (
        "business.change_invoice",
        "billing: sums follow the payments and credit notes",
    ),
    (
        "business.send_invoice",
        "billing: sums follow the payments and credit notes",
    ),
    (
        "business.credit_invoice",
        "billing: sums follow the payments and credit notes",
    ),
    (
        "business.registered",
        "billing: sums follow the payments and credit notes",
    ),
    (
        "business.open_invoice",
        "billing: sums follow the payments and credit notes",
    ),
    (
        "business.match_payment",
        "billing: sums follow the payments and credit notes",
    ),
    (
        "business.create_collection",
        "billing: sums follow the payments and credit notes",
    ),
    (
        "business.change_collection",
        "billing: sums follow the payments and credit notes",
    ),
    (
        "business.close_collection",
        "billing: sums follow the payments and credit notes",
    ),
    (
        "business.take_reminders",
        "billing: sums follow the payments and credit notes",
    ),
    (
        "business.notices_done",
        "billing: sums follow the payments and credit notes",
    ),
    (
        "business.book_payment",
        "money in and back: the engine says so, counted once",
    ),
    (
        "business.return_payment",
        "money in and back: the engine says so, counted once",
    ),
    (
        "business.ask_export",
        "statements of a wallet of the company",
    ),
    (
        "business.export_made",
        "statements of a wallet of the company",
    ),
    ("business.fetched", "statements of a wallet of the company"),
    (
        "business.plan_deliveries",
        "statements of a wallet of the company",
    ),
    (
        "business.delivered",
        "statements of a wallet of the company",
    ),
    (
        "business.set_floor",
        "statements of a wallet of the company",
    ),
    ("business.warn", "statements of a wallet of the company"),
    (
        "business.take_call",
        "company software: a registered key, each call once",
    ),
    (
        "business.revoke_technical_user",
        "company software: a registered key, each call once",
    ),
    ("business.clear_old", "removes only what cannot be repeated"),
];

const TABLES: &[(&str, &str)] = &[
    (
        "business.kit_deliveries",
        "the shared view of the kit, kept by it",
    ),
    (
        "business.kit_inbox",
        "the shared view of the kit, kept by it",
    ),
    (
        "business.kit_jobs",
        "the shared view of the kit, kept by it",
    ),
    (
        "business.kit_outbox",
        "the shared view of the kit, kept by it",
    ),
    (
        "business.kit_requests",
        "the shared view of the kit, kept by it",
    ),
    (
        "business.kit_subjects",
        "the shared view of the kit, kept by it",
    ),
];
