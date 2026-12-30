-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.offer (application_id, version, decision_number, currency, amount_minor,
    paid_out, term, total_cost, yearly_cost, cost_method, penalty_text_code, cancellation_days,
    schedule, planned_payout, first_due_days, content, contract_hash, fact_sheet_ref,
    contract_ref, validity_days, valid_until, needs_guarantor)
SELECT s.j->>'application_id', 1 + (SELECT count(*)::integer FROM lending.offer AS o
        WHERE o.application_id = s.j->>'application_id'),
    (SELECT max(d.number) FROM lending.decision AS d
        WHERE d.application_id = s.j->>'application_id'),
    s.j->>'currency', (s.j->>'amount')::bigint, (s.j->>'paid_out')::bigint,
    (s.j->>'term')::integer, (s.j->>'total_cost')::bigint, (s.j->>'yearly_cost')::integer,
    s.j->>'cost_method', s.j->>'penalty_text_code', (s.j->>'cancellation_days')::integer,
    s.j->'schedule', (s.j->>'planned_payout')::date, (s.j->>'first_due_days')::integer,
    s.j->>'content', '', s.j->>'fact_sheet_ref', s.j->>'contract_ref',
    (s.j->>'validity_days')::integer, transaction_timestamp(), (s.j->>'needs_guarantor')::boolean
FROM (SELECT $1::text::jsonb AS j) AS s
