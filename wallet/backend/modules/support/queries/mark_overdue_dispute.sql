-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.dispute SET overdue_at = transaction_timestamp(), new_due_at = $2
WHERE id = $1 AND overdue_at IS NULL AND state NOT IN ('decided', 'closed')
