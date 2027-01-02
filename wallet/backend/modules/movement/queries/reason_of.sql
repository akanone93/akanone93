-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT v.reason_code, coalesce(c.amount, 0) FROM movement.reversal AS v
    LEFT JOIN movement.reversal_claim AS c ON c.movement_id = v.movement_id
    WHERE v.movement_id = $1 LIMIT 1
