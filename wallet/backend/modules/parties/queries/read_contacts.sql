-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, c.type, c.value, c.state, c.method, to_char(c.verified_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'), c.is_primary
FROM party.contact AS c WHERE c.party_id = $1 AND c.state IN ('pending', 'verified')
ORDER BY c.type, c.state = 'verified' DESC, c.is_primary DESC, c.id
LIMIT 100
