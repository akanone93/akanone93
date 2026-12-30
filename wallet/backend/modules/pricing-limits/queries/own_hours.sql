-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT limit_code, from_minute::bigint, to_minute::bigint, waiting_from_minute::bigint,
    pricing.ms(waiting_from)
FROM pricing.own_hours WHERE party = $1
ORDER BY limit_code
LIMIT 1000
