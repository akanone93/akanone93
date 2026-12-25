-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.merchant_id, o.till, o.valid_until FROM migration.old_code AS o
JOIN migration.run AS u ON u.id = o.run_id AND NOT u.rolling_back
WHERE o.environment = 'live' AND o.value_hash = $1 AND o.valid_until > transaction_timestamp()
LIMIT 1
