-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT i.object_type, encode(i.key_hash, 'hex'), i.target, encode(i.content_hash, 'hex')
FROM jsonb_to_recordset($2::text::jsonb) AS x (t text, k text)
JOIN migration.imported AS i ON i.environment = $1 AND i.object_type = x.t AND i.key_hash = decode(x.k, 'hex') AND NOT i.removed
LIMIT 100000000
