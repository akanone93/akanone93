-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.payment_wait
SET confirmed_by = $2, relation_id = $3, approval_id = $4, confirmed_at = transaction_timestamp()
WHERE movement_id = $1 AND confirmed_by IS NULL AND until_at >= transaction_timestamp()
