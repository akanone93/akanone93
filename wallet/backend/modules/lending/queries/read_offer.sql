-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT json_build_object('version', o.version, 'currency', o.currency, 'amount', o.amount_minor,
    'paid_out', o.paid_out, 'term', o.term, 'total_cost', o.total_cost,
    'yearly_cost', o.yearly_cost, 'cost_method', o.cost_method,
    'penalty_text_code', o.penalty_text_code, 'cancellation_days', o.cancellation_days,
    'schedule', o.schedule, 'planned_payout', o.planned_payout,
    'first_due_days', o.first_due_days, 'contract_hash', o.contract_hash,
    'fact_sheet_ref', o.fact_sheet_ref, 'contract_ref', o.contract_ref,
    'valid_until', to_char(o.valid_until AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'opened_at', to_char(o.opened_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'accepted_at', to_char(o.accepted_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'void', o.void, 'needs_guarantor', o.needs_guarantor)::text,
    o.valid_until <= transaction_timestamp()
FROM lending.offer AS o WHERE o.application_id = $1
ORDER BY o.version DESC LIMIT 1
