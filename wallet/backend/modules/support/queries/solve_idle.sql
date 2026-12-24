-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.conversation AS c SET state = 'solved', solved_at = transaction_timestamp(),
    assignee = NULL, claimed_at = NULL, etag = c.etag + 1
WHERE c.state = 'waiting_customer'
    AND c.waiting_since <= transaction_timestamp() - make_interval(secs => $1::bigint)
RETURNING c.id
