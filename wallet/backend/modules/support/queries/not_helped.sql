-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.conversation AS c SET not_helped = c.not_helped + 1
WHERE c.id = $1 AND c.assistant AND EXISTS (SELECT 1 FROM support.message AS m
    WHERE m.conversation_id = c.id AND m.seq = c.last_seq AND m.author = 'assistant')
