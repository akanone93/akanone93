-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.purchase SET state = 'succeeded', paid_at = transaction_timestamp(),
    ended_at = transaction_timestamp(),
    next_ask_at = CASE WHEN kind = 'merchant' THEN NULL ELSE transaction_timestamp() END
WHERE id = $1 AND movement_id = $2 AND state = 'submitted'
