-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT ON (t.kind, t.content_hash) t.kind, encode(t.content_hash, 'hex'), t.result
FROM config.member m JOIN config.trial t ON t.kind = m.kind AND t.content_hash = m.content_hash AND t.run = 'trial'
WHERE m.release_id = $1
ORDER BY t.kind, t.content_hash
LIMIT 1000
