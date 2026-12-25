-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.party_id, s.state, s.going_back, s.since_ms, coalesce(s.attempt, '00000000-0000-0000-0000-000000000000')
FROM migration.switch AS s WHERE NOT s.told OR s.going_back OR s.state = 'switching'
ORDER BY s.party_id LIMIT 1000
