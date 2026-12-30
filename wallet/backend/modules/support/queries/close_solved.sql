-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.conversation AS c SET state = 'closed', etag = c.etag + 1
WHERE c.state = 'solved'
    AND c.solved_at <= transaction_timestamp() - make_interval(secs => $1::bigint)
RETURNING c.id
