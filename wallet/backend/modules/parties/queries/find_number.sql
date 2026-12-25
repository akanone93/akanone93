-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT p.id, p.kind, p.state, p.contact_key FROM party.identity_number AS n
JOIN party.party AS p ON p.id = party.survivor(n.party_id)
WHERE n.register = $1 AND n.number_hash = $2 AND p.state <> 'erased'
ORDER BY p.id LIMIT $3
