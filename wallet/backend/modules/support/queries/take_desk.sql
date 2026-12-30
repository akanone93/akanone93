-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.desk_entry SET asked_at = transaction_timestamp()
WHERE id = (SELECT e.id FROM support.desk_entry AS e
    WHERE e.delivered_at IS NULL
        AND (e.asked_at IS NULL OR e.asked_at <= transaction_timestamp() - make_interval(secs => $1::bigint))
        AND NOT EXISTS (SELECT 1 FROM support.desk_entry AS o WHERE o.conversation_id = e.conversation_id
            AND o.delivered_at IS NULL AND o.id < e.id)
        AND NOT EXISTS (SELECT 1 FROM support.message AS m JOIN support.attachment AS a ON a.id = m.attachment_id
            WHERE m.conversation_id = e.conversation_id AND m.seq = e.seq AND a.scan = 'checking')
    ORDER BY e.asked_at NULLS FIRST, e.id LIMIT 1 FOR UPDATE SKIP LOCKED)
RETURNING id, conversation_id, kind, seq
