-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.held_use (item_id)
SELECT d.item_id FROM identity.held_item AS i
JOIN identity.held_decision AS d ON d.item_id = i.id
WHERE i.party_id = $1 AND i.kind = $2 AND i.subject = $3 AND d.allowed
    AND d.until > transaction_timestamp()
    AND NOT EXISTS (SELECT FROM identity.held_use AS u WHERE u.item_id = d.item_id)
ORDER BY d.decided_at LIMIT 1
ON CONFLICT (item_id) DO NOTHING
RETURNING item_id
