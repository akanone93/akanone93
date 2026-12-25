-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.conversation AS c SET assignee = $3, claimed_at = transaction_timestamp(),
    etag = c.etag + 1
WHERE c.id = $1 AND c.etag = $2 AND c.state IN ('waiting_staff', 'waiting_customer')
    AND (c.assignee IS NULL OR c.assignee = $3
        OR c.claimed_at <= transaction_timestamp() - make_interval(secs => $4::bigint))
