-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.party_id, a.scan, a.media,
    (SELECT count(*) FROM support.part AS p WHERE p.attachment_id = a.id)
FROM support.attachment AS a
JOIN support.conversation AS c ON c.id = a.conversation_id
WHERE a.id = $1
LIMIT 1
