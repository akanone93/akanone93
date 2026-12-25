-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.dispute_money SET confirmed_at = transaction_timestamp()
WHERE movement_id = $1 AND state = 'done' AND confirmed_at IS NULL
