-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.termination_payout SET state = CASE WHEN $2::text IS NULL THEN 'failed'
    ELSE 'paid' END, movement_id = $2
WHERE payout_id = $1::text::uuid AND state = 'sending' RETURNING wallet_id
