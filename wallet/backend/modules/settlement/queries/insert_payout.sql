-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO settlement.payout (batch_id, attempt, amount, currency, pay_to, destination_id, outcome)
SELECT b.id, b.attempt + 1, b.payout, b.currency, $2, $3, 'pending'
FROM settlement.batch b WHERE b.id = $1 AND b.state = 'approved'
