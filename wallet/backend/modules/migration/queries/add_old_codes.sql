-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO migration.old_code (environment, value_hash, till, merchant_id, valid_until, run_id)
SELECT $1, decode(x.value_hash, 'hex'), x.till, x.merchant, transaction_timestamp() + make_interval(days => $4), $2
FROM jsonb_to_recordset($3::text::jsonb) AS x (value_hash text, till text, merchant text)
WHERE NOT EXISTS (SELECT FROM migration.old_code AS o JOIN migration.run AS u ON u.id = o.run_id
    WHERE o.environment = $1 AND o.value_hash = decode(x.value_hash, 'hex') AND u.state <> 'rolled_back')
ON CONFLICT DO NOTHING
