-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.id, a.conversation_id, c.party_id, a.finding
FROM support.attachment AS a JOIN support.conversation AS c ON c.id = a.conversation_id
WHERE a.scan = 'rejected' AND a.told_at IS NULL AND a.completed_at IS NOT NULL
ORDER BY a.completed_at LIMIT 50
