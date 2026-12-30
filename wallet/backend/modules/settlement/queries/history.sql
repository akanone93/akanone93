-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT (SELECT count(*) FROM settlement.batch b
        WHERE b.counterparty = $1 AND b.currency = $2 AND b.state = 'paid'),
    (SELECT coalesce(avg(t.payout), 0)::bigint FROM (SELECT b.payout FROM settlement.batch b
        WHERE b.counterparty = $1 AND b.currency = $2 AND b.state = 'paid'
        ORDER BY b.number DESC LIMIT $3) AS t),
    (SELECT count(*) FROM settlement.batch b WHERE b.counterparty = $1 AND b.currency = $2
        AND b.kind = 'instant' AND b.business_date = ($4::text)::date)
LIMIT 1
