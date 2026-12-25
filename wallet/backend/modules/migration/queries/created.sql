-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT l.step, l.object_type, encode(l.key_hash, 'hex'), l.target
FROM migration.run AS r
JOIN migration.line AS l ON l.run_id = r.id AND l.generation = r.generation AND l.result = 'created'
JOIN migration.imported AS i ON i.environment = r.environment AND i.object_type = l.object_type
    AND i.key_hash = l.key_hash AND i.run_id = r.id AND NOT i.removed
WHERE r.id = $1 AND l.object_type NOT IN ('opening_balance', 'history', 'code_translation')
ORDER BY l.step DESC, l.line DESC
LIMIT 100000000
