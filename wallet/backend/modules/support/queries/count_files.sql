-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM support.attachment AS a
WHERE a.conversation_id = $1 AND (a.scan <> 'rejected' OR a.completed_at IS NOT NULL) LIMIT 1
