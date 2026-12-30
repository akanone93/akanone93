-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.day::text FROM (
    SELECT $3::text::date AS day
    UNION
    (SELECT s.business_date FROM wallet.statement AS s
        WHERE s.account_id = $2 AND s.business_date > $3::text::date
        ORDER BY s.business_date LIMIT 1)
) AS d
WHERE EXISTS (SELECT FROM wallet.proof AS p
    WHERE p.currency = $1 AND p.business_date = d.day AND p.kind = 'daily')
ORDER BY d.day
