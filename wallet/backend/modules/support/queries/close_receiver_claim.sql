-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.receiver_claim SET result_code = $2, paid_by = $3, statement = $4,
    closed_by = $5, closed_second = $6, closed_at = transaction_timestamp()
WHERE movement_id = $1 AND result_code IS NULL
    AND NOT EXISTS (SELECT 1 FROM support.receiver_claim AS o WHERE o.paid_by = $3)
