-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.conversation SET state = 'solved', solved_at = transaction_timestamp(),
    assignee = NULL, claimed_at = NULL, waiting_since = NULL
WHERE owner = $1 AND state IN ('waiting_staff', 'waiting_customer')
