-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Stored totals of settled days, and those of the lines for days that are not settled yet.
SELECT to_char(t.business_date, 'YYYY-MM-DD'), t.code, t.currency, t.debit, t.credit
FROM ledger.day_total AS t WHERE t.business_date = ANY ($1::text[]::date[])
UNION ALL
SELECT to_char(l.business_date, 'YYYY-MM-DD'), a.code, l.currency,
    coalesce(sum(l.amount) FILTER (WHERE l.side = 'debit'), 0)::bigint,
    coalesce(sum(l.amount) FILTER (WHERE l.side = 'credit'), 0)::bigint
FROM ledger.day AS d JOIN ledger.line AS l ON l.business_date = d.business_date
JOIN ledger.account AS a ON a.id = l.account_id
WHERE d.settled_at IS NULL AND d.business_date = ANY ($1::text[]::date[])
    AND l.business_date = ANY ($1::text[]::date[])
GROUP BY l.business_date, a.code, l.currency
ORDER BY 1, 2, 3 LIMIT 100000
