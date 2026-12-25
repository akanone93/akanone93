-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.conversation AS c SET assistant_asked_at = transaction_timestamp()
WHERE c.id = (SELECT d.id FROM support.conversation AS d
    WHERE d.assistant_due IS NOT NULL AND d.assistant_asked_at IS NULL
        AND d.state = 'waiting_staff'
    ORDER BY d.assistant_due LIMIT 1 FOR UPDATE SKIP LOCKED)
RETURNING c.id, c.party_id, c.owner, c.language, c.context, c.asker, c.last_seq
