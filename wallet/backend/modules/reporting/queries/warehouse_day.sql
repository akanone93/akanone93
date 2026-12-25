-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT CASE WHEN bool_and(state = 'delivered') THEN 'delivered' ELSE 'queued' END,
    encode(sha256(string_agg(sha256, ''::bytea ORDER BY data_set COLLATE "C", schema_version)),
        'hex')
FROM report.warehouse_batch
WHERE day = $1::text::date
HAVING count(*) > 0
LIMIT 1
