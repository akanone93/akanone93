-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.purchase SET state = 'failed', end_cause = $3, ended_at = transaction_timestamp()
WHERE id = $1 AND movement_id = $2 AND state = 'submitted'
