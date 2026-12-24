-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.batch_id, p.attempt, p.destination_id, p.pay_to FROM settlement.payout p
WHERE p.movement_id = $1 AND p.outcome = 'completed' AND p.returned_at IS NULL
LIMIT 1
