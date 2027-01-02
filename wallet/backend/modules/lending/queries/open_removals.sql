-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT r.loan_id, l.borrower,
    coalesce((SELECT b.content FROM lending.bureau_record AS b WHERE b.loan_id = l.id
            ORDER BY b.period DESC, b.number DESC LIMIT 1),
        json_build_object('period', to_char(l.disbursed_on, 'YYYY-MM'), 'currency', l.currency,
            'principal', l.principal, 'outstanding', l.outstanding, 'overdue', 0,
            'daysLate', l.days_late, 'state', l.state, 'openedOn', l.disbursed_on)::text)
FROM lending.removal AS r
    JOIN lending.loan AS l ON l.id = r.loan_id
WHERE NOT r.sent ORDER BY r.loan_id LIMIT $1
