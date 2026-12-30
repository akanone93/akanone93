-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.party_id, c.team, c.external_ref, m.id, m.author, m.body, a.id, a.media, a.scan, c.state
FROM support.conversation AS c
LEFT JOIN support.message AS m ON m.conversation_id = c.id AND m.seq = $2
LEFT JOIN support.attachment AS a ON a.id = m.attachment_id
WHERE c.id = $1 LIMIT 1
