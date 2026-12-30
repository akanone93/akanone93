-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.conversation AS c SET state = 'solved', solved_at = transaction_timestamp(),
    assignee = NULL, claimed_at = NULL, etag = c.etag + 1
WHERE c.id = $1 AND c.state IN ('waiting_staff', 'waiting_customer')
