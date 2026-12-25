-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT ON (c.value_hash) c.value_hash, p.id, n.display, p.contact_key
FROM party.contact AS c
JOIN party.party AS p ON p.id = c.party_id AND p.state = 'active' AND p.findable
    AND p.kind = 'person'
JOIN party.name AS n ON n.party_id = p.id
WHERE c.value_hash = ANY ($1) AND c.type = 'phone' AND c.state = 'verified'
ORDER BY c.value_hash, n.script
LIMIT 2000
