-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT encode(o.value_hash, 'hex'), o.merchant_id, o.till
FROM jsonb_to_recordset($2::text::jsonb) AS x (value_hash text)
JOIN migration.old_code AS o ON o.environment = $1 AND o.value_hash = decode(x.value_hash, 'hex')
JOIN migration.run AS u ON u.id = o.run_id AND u.state <> 'rolled_back'
LIMIT 100000
