-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT sum(c.amount)::bigint
FROM insight.counted($1, $2::text::date, $3::text::date) AS c
WHERE c.direction = 'out' AND c.currency = $4 AND c.account_id = $5
    AND NOT EXISTS (SELECT 1 FROM insight.recurring AS r
        WHERE r.party_id = $1 AND r.receiver_key = c.receiver_key AND r.currency = c.currency
            AND r.state <> 'dismissed'
            AND abs(c.amount::numeric - r.usual_amount) * 100 <= r.usual_amount::numeric * $6::integer)
GROUP BY c.day ORDER BY c.day LIMIT 100
