-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.complaint
SET state = 'waiting_customer', waiting_since = transaction_timestamp(), step_by = $2
WHERE id = $1 AND assignee = $2 AND state IN ('checking', 'escalated')
