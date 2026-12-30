-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT CASE WHEN latest.result = 'covered' AND day.result = 'covered'
    THEN least(latest.own_money, day.own_money) ELSE 0 END
FROM (SELECT p.result, p.own_money FROM wallet.proof AS p WHERE p.currency = $1
    ORDER BY p.made_at DESC LIMIT 1) AS latest
CROSS JOIN (SELECT p.result, p.own_money FROM wallet.proof AS p WHERE p.currency = $1
    ORDER BY p.business_date DESC, p.version DESC LIMIT 1) AS day
