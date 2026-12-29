-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT f.made_on::text, f.currency, f.made_at, d.expected, d.low, d.high
FROM (SELECT x.made_on, x.currency, x.made_at, x.expected, x.low, x.high
    FROM insight.forecast AS x WHERE x.party_id = $1 AND x.account_id = $2
    ORDER BY x.made_on DESC LIMIT 1) AS f,
    unnest(f.expected, f.low, f.high) WITH ORDINALITY AS d (expected, low, high, ahead)
ORDER BY d.ahead LIMIT 30
