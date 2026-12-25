-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.customer_no, jsonb_build_object('customerNo', a.customer_no,
    'askedAt', to_char(a.deletion_asked_at AT TIME ZONE 'UTC',
        'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    'dueAt', to_char(a.deletion_due_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'))::text
FROM market.access AS a
WHERE a.partner_id = $1 AND a.deletion_state IN ('told', 'overdue')
    AND ($2::text IS NULL OR a.customer_no > $2)
ORDER BY a.customer_no LIMIT $3
