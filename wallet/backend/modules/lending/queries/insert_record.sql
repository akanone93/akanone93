-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.bureau_record (loan_id, period, number, borrower, content, content_hash)
SELECT l.id, $2, 1 + (SELECT count(*)::integer FROM lending.bureau_record AS b
        WHERE b.loan_id = l.id AND b.period = $2), l.borrower,
    json_build_object('loanId', l.id, 'period', $2::text, 'productCode', l.product_code,
        'currency', l.currency, 'principal', l.principal, 'outstanding', l.outstanding,
        'state', l.state, 'daysLate', l.days_late, 'arrearsClass', l.arrears_class,
        'openedOn', l.disbursed_on,
        -- Principal of the instalments past their pay date and interest of periods that ran out.
        'overdue', greatest(0, least(l.outstanding, coalesce((SELECT sum((x->>'principal')::bigint)
                FROM jsonb_array_elements(l.schedule) AS x
                WHERE (x->>'pay')::date < $3::text::date), 0) - (l.principal - l.outstanding)))
            + greatest(0, l.interest_due - l.period_posted))::text, ''
FROM lending.loan AS l WHERE l.id = $1
ON CONFLICT (loan_id, period) WHERE state <> 'corrected' DO NOTHING
