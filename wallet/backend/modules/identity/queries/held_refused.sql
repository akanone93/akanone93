-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT true FROM identity.held_item AS i
JOIN identity.held_decision AS d ON d.item_id = i.id
WHERE i.party_id = $1 AND i.kind = $2 AND i.subject = $3 AND NOT d.allowed
    AND d.until > transaction_timestamp()
LIMIT 1
