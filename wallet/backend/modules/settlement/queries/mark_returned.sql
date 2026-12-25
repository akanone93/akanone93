-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE settlement.payout SET returned_at = transaction_timestamp()
WHERE batch_id = $1 AND attempt = $2 AND returned_at IS NULL
