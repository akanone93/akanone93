-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.id, m.seq, m.author, m.body, m.created_at, a.id, a.kind, a.media, a.size, a.scan
FROM support.message AS m LEFT JOIN support.attachment AS a ON a.id = m.attachment_id
WHERE m.conversation_id = $1 AND m.seq > $2
ORDER BY m.seq LIMIT 200
