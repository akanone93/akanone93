-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT (json_build_object('id', l.id, 'application_id', l.application_id, 'borrower', l.borrower,
    'product_code', l.product_code, 'product_version', l.product_version,
    'currency', l.currency, 'principal', l.principal, 'paid_out', l.paid_out,
    'total_cost', l.total_cost, 'payout_target', l.payout_target, 'term', o.term,
    'planned_payout', o.planned_payout, 'cancellation_days', o.cancellation_days, 'first_due_days', l.first_due_days,
    'schedule', l.schedule, 'state', l.state, 'outstanding', l.outstanding,
    'interest_due', l.interest_due, 'penalty_due', l.penalty_due, 'costs_due', l.costs_due,
    'accrued_to', l.accrued_to, 'period_fraction', l.period_fraction::text,
    'period_posted', l.period_posted, 'disbursed_on', l.disbursed_on, 'auto_state', l.auto_state,
    'auto_source', l.auto_source, 'auto_partial', l.auto_partial,
    'mandate_ref', l.mandate_ref, 'version', l.version, 'party_id', l.party_id,
    'frozen', l.frozen, 'penalty_stopped', l.penalty_stopped, 'paused_until', l.paused_until,
    'day_done', l.day_done, 'days_late', l.days_late, 'arrears_class', l.arrears_class)::jsonb
    || coalesce((SELECT jsonb_build_object('penalty_number', p.number,
            'penalty_to', p.business_date, 'penalty_fraction', p.fraction::text,
            'penalty_total', p.total)
        FROM lending.penalty AS p WHERE p.loan_id = l.id
        ORDER BY p.number DESC LIMIT 1), '{}'::jsonb))::text
FROM lending.loan AS l
    JOIN lending.offer AS o ON o.application_id = l.application_id AND o.version = l.offer_version
WHERE l.id = ANY ($1)
ORDER BY l.id LIMIT 1000
