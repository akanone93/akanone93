-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE settlement.batch SET state = $2, movement_id = $3,
    paid_at = CASE WHEN $2 = 'paid' THEN date_trunc('milliseconds', transaction_timestamp()) END
WHERE id = $1 AND state = 'paying'
