-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id, p.kind, p.state, p.contact_key FROM party.party AS p
JOIN party.contact AS c ON c.party_id = p.id
WHERE c.value_hash = $1 AND c.type = $2 AND c.state = 'verified' AND p.state <> 'erased'
ORDER BY p.id LIMIT $3
