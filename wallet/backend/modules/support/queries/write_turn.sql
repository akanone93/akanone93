-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.conversation AS c SET
    last_seq = c.last_seq + 1,
    etag = c.etag + 1,
    state = $2,
    waiting_since = CASE WHEN c.state = $2 AND $2 = 'waiting_staff' THEN c.waiting_since
        ELSE transaction_timestamp() END,
    first_answered_at = coalesce(c.first_answered_at, CASE WHEN $3 THEN transaction_timestamp() END)
WHERE c.id = $1
RETURNING c.last_seq, date_trunc('milliseconds', transaction_timestamp())
