-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT NOT EXISTS (
    SELECT FROM (SELECT o.currency, o.old_total FROM migration.total AS o WHERE o.run_id = $1) AS t
    FULL JOIN (SELECT upper(substr(g.name, 5)) AS currency, g.value FROM migration.figure AS g
        WHERE g.run_id = $1 AND g.phase = 'trial' AND starts_with(g.name, 'sum_')) AS f
        ON f.currency = t.currency
    WHERE coalesce(t.old_total, 0) <> coalesce(f.value, 0))
LIMIT 1
