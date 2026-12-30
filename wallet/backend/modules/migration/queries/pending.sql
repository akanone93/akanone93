-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT l.step, l.object_type, l.line, encode(l.key_hash, 'hex'), encode(l.content_hash, 'hex'),
    l.sealed, coalesce(m.state, ''), coalesce(m.party_id, ''), coalesce(m.attributes, '')
FROM migration.line AS l
LEFT JOIN migration.match AS m ON m.run_id = l.run_id AND m.generation = l.generation
    AND m.step = l.step AND m.line = l.line
WHERE l.run_id = $1 AND l.generation = $2 AND l.result IS NULL AND (l.taken OR NOT $4)
ORDER BY l.step, l.line LIMIT $3
