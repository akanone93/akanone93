-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE config.feature_state SET change_id = $3, asked_by = $4, asked_second = $5,
    asked_reason = $6, asked_at = $7::text::timestamptz
WHERE name = $1 AND number = $2 AND emergency_off
RETURNING number
