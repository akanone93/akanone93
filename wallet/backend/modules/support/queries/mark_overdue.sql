-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.complaint SET overdue_alerted_at = transaction_timestamp()
WHERE id = ANY ($1) AND overdue_alerted_at IS NULL
