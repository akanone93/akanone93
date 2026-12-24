-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO config.feature_state (name, emergency_off, by_staff, second_staff, reason)
VALUES ($1, $2, $3, $4, $5)
ON CONFLICT (name) DO UPDATE SET emergency_off = EXCLUDED.emergency_off, by_staff = EXCLUDED.by_staff,
    second_staff = EXCLUDED.second_staff, reason = EXCLUDED.reason,
    at = date_trunc('milliseconds', clock_timestamp())
RETURNING to_char(at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
