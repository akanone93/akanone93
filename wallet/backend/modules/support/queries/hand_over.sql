-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.conversation AS c SET team = $3, assignee = NULL, claimed_at = NULL,
    etag = c.etag + 1
WHERE c.id = $1 AND c.etag = $2 AND c.state IN ('waiting_staff', 'waiting_customer')
    AND (c.assignee IS NULL OR c.assignee = $4
        OR c.claimed_at <= transaction_timestamp() - make_interval(secs => $5::bigint))
