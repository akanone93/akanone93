-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.conversation AS c SET assignee = NULL, claimed_at = NULL, etag = c.etag + 1
WHERE c.assignee IS NOT NULL
    AND c.claimed_at <= transaction_timestamp() - make_interval(secs => $1::bigint)
