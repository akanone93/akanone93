-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.complaint SET notice_sent_at = transaction_timestamp()
WHERE id IN (SELECT c.id FROM support.complaint AS c
    WHERE NOT c.done AND c.notice_sent_at IS NULL
        AND c.due <= transaction_timestamp() + make_interval(secs => $1::bigint)
    ORDER BY c.id LIMIT 100 FOR UPDATE SKIP LOCKED)
RETURNING id, party_id, number, due, state
