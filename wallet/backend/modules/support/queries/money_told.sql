-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.dispute_money SET told_at = transaction_timestamp()
WHERE dispute_id = $1 AND act = $2 AND round = $3 AND told_at IS NULL
