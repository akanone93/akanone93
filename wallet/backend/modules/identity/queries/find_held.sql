-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT i.party_id, i.expires_at > transaction_timestamp()
    AND NOT EXISTS (SELECT FROM identity.held_decision AS d WHERE d.item_id = i.id)
FROM identity.held_item AS i WHERE i.id = $1
LIMIT 1
