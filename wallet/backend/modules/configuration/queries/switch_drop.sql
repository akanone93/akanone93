-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE config.feature_state SET change_id = NULL, asked_by = NULL, asked_second = NULL,
    asked_reason = NULL, asked_at = NULL
WHERE name = $1 AND number = $2 AND change_id = $3 AND emergency_off
RETURNING number
