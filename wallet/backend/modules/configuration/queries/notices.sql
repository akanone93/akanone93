-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, services, to_char(starts_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'), to_char(ends_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'), text_keys, state FROM config.maintenance
WHERE state IN ('announced', 'running') AND ends_at > transaction_timestamp() - interval '1 day'
ORDER BY ends_at, id
LIMIT 100
