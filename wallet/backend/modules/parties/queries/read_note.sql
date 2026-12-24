-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT n.module, n.owner_id, n.kind, n.text, p.contact_key
FROM party.note AS n
JOIN party.party AS p ON p.id = n.owner_id AND p.state <> 'erased'
WHERE n.id = $1 AND (n.expires_at IS NULL
    OR n.expires_at > greatest(clock_timestamp(), $2::text::timestamptz))
LIMIT 1
