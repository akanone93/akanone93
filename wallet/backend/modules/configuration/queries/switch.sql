-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO config.feature_state (name, emergency_off, by_staff, reason)
VALUES ($1, true, $2, $3)
ON CONFLICT (name) DO UPDATE SET number = config.feature_state.number + 1, emergency_off = true,
    by_staff = EXCLUDED.by_staff, second_staff = NULL, reason = EXCLUDED.reason, change_id = NULL,
    asked_by = NULL, asked_second = NULL, asked_reason = NULL, asked_at = NULL,
    at = date_trunc('milliseconds', clock_timestamp())
RETURNING to_char(at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
