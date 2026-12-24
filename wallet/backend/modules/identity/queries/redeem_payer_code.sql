-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.payer_code SET state = 'redeemed', redeemed_by = $2, redeemed_for = $3::text::uuid,
    redeemed_operation = $4, redeemed_movement = $5, redeemed_total = $6
WHERE approval_id = $1 AND state = 'active'
