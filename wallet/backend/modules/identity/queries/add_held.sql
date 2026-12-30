-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.held_item (id, party_id, kind, subject, expires_at)
SELECT $1, $2, $3, $4, transaction_timestamp() + make_interval(secs => $5::integer)
WHERE NOT EXISTS (SELECT FROM identity.held_item AS i
    WHERE i.party_id = $2 AND i.kind = $3 AND i.subject = $4
        AND i.expires_at > transaction_timestamp()
        AND NOT EXISTS (SELECT FROM identity.held_decision AS d WHERE d.item_id = i.id))
RETURNING id
