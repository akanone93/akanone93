-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.desk_entry (conversation_id, kind, seq)
SELECT c.id, 'close', c.last_seq FROM support.conversation AS c
WHERE c.id = ANY ($1)
    AND EXISTS (SELECT 1 FROM support.desk_entry AS e WHERE e.conversation_id = c.id)
