-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- The last closing balance up to a closed day. An empty answer means that the day is not closed.
SELECT w.id, a.currency, coalesce(b.booked, 0)
FROM unnest($1::uuid[]) WITH ORDINALITY AS w (id, place)
JOIN ledger.account AS a ON a.id = w.id
LEFT JOIN LATERAL (
    SELECT CASE a.normal_side WHEN 'debit' THEN c.booked_debit - c.booked_credit
        ELSE c.booked_credit - c.booked_debit END AS booked
    FROM ledger.day_balance AS c
    WHERE c.account_id = w.id AND c.business_date <= $2::text::date
    ORDER BY c.business_date DESC LIMIT 1
) AS b ON true
ORDER BY w.place LIMIT 100
