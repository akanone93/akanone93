-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT name, number, change_id, to_char(asked_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'), asked_by
FROM config.feature_state
WHERE change_id IS NOT NULL AND emergency_off
ORDER BY name
LIMIT 100
