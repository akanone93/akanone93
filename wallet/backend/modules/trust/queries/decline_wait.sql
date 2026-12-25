-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE trust.payment_wait
SET declined_by = $2, declined_at = transaction_timestamp(), decline_note = $3
WHERE movement_id = $1 AND confirmed_by IS NULL AND declined_by IS NULL
    AND until_at >= transaction_timestamp()
