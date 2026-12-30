-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_timestamp($1::bigint / 1000.0) <= transaction_timestamp()
    AND NOT EXISTS (SELECT FROM migration.switch AS s WHERE s.state = 'switching' OR s.going_back)
    AND NOT EXISTS (SELECT FROM migration.run AS r
        WHERE r.environment = 'live' AND r.state = 'running')
LIMIT 1
