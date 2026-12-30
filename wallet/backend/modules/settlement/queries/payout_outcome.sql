-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE settlement.payout SET outcome = $3, movement_id = coalesce($4, movement_id), reason = $5
WHERE batch_id = $1 AND attempt = $2 AND outcome = 'pending'
