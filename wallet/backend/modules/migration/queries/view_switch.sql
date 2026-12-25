-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.state, s.going_back, s.told, coalesce(s.switched_ms, 0), coalesce(s.back_until_ms, 0)
FROM migration.switch AS s WHERE s.party_id = $1
LIMIT 1
