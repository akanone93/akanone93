-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.attempt, p.amount, p.pay_to, p.destination_id, p.outcome, p.movement_id
FROM settlement.payout p WHERE p.batch_id = $1 ORDER BY p.attempt DESC LIMIT 1
