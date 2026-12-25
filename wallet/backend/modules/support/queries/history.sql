-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.id, m.author, m.body FROM support.message AS m
WHERE m.conversation_id = $1 AND m.body IS NOT NULL ORDER BY m.seq DESC LIMIT 11
