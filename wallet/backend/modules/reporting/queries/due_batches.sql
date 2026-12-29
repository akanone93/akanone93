-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT day::text, data_set, schema_version, content, alerted,
    (extract(epoch FROM first_try) * 1000)::bigint
FROM report.warehouse_batch
WHERE state = 'queued'
ORDER BY day, data_set, schema_version
LIMIT 100
