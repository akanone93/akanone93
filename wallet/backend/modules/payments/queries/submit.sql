-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.purchase SET state = 'submitted', movement_id = $2,
    submitted_at = transaction_timestamp()
WHERE id = $1 AND state = 'prepared'
