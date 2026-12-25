-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.dispute_outbox SET delivered_at = transaction_timestamp()
WHERE id = $1 AND delivered_at IS NULL
