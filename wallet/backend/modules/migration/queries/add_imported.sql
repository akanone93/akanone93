-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO migration.imported (environment, object_type, key_hash, target, run_id, line, content_hash)
SELECT $1, x.object_type, decode(x.key_hash, 'hex'), x.target, $2, x.line, decode(x.content_hash, 'hex')
FROM jsonb_to_recordset($3::text::jsonb) AS x (object_type text, key_hash text, target text,
    line integer, content_hash text)
ON CONFLICT (environment, object_type, key_hash) DO UPDATE SET target = excluded.target,
    run_id = excluded.run_id, line = excluded.line, content_hash = excluded.content_hash, removed = false
WHERE migration.imported.removed
