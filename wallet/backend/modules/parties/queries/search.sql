-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id, p.kind, p.state, p.contact_key FROM party.party AS p
JOIN party.name_part AS n ON n.party_id = p.id
WHERE p.dob_hash = $1 AND n.part_hash = ANY ($2) AND p.state <> 'erased'
    AND party.survivor(p.id) = p.id
GROUP BY p.id
HAVING count(*) = $3
ORDER BY p.id LIMIT $4
