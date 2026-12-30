-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id, r.snapshot_number, r.institution, r.environment, r.effect, r.change_id,
    to_char(r.not_before AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'), to_char(r.effective_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'), r.created_by
FROM config.release r WHERE r.id = ANY ($1)
ORDER BY r.snapshot_number, r.id
LIMIT 10000
