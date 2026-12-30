-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.batch_id || '.' || p.attempt, p.movement_id, p.amount
FROM settlement.payout p JOIN settlement.batch b ON b.id = p.batch_id
WHERE b.counterparty = $1 AND p.outcome = 'completed' AND p.returned_at IS NULL
ORDER BY p.batch_id LIMIT 1
