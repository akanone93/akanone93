-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE config.feature_state SET emergency_off = false, by_staff = asked_by,
    second_staff = asked_second, reason = asked_reason,
    at = date_trunc('milliseconds', clock_timestamp())
WHERE name = $1 AND number = $2 AND change_id = $3 AND emergency_off
RETURNING number
