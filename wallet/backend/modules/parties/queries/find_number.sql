-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id, p.kind, p.state, p.contact_key FROM party.party AS p
JOIN party.identity_number AS n ON n.party_id = p.id
WHERE n.register = $1 AND n.number_hash = $2 AND p.state <> 'erased'
ORDER BY p.id LIMIT $3
