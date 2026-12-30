-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.attachment SET asked_at = transaction_timestamp()
WHERE id = (SELECT a.id FROM support.attachment AS a WHERE a.scan = 'checking'
        AND (a.asked_at IS NULL OR a.asked_at <= transaction_timestamp() - make_interval(secs => $1::bigint))
    ORDER BY a.asked_at NULLS FIRST LIMIT 1 FOR UPDATE SKIP LOCKED)
RETURNING id, conversation_id, kind, media, sha256
