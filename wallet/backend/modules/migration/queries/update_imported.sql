-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE migration.imported AS i SET content_hash = decode(x.content_hash, 'hex'), run_id = $2, line = x.line
FROM jsonb_to_recordset($3::text::jsonb) AS x (object_type text, key_hash text, line integer, content_hash text)
WHERE i.environment = $1 AND i.object_type = x.object_type AND i.key_hash = decode(x.key_hash, 'hex')
