-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.complaint SET state = 'checking', step_by = $2, step_reason = 'reply',
    waiting_since = NULL
WHERE id = $1 AND state = 'waiting_customer'
