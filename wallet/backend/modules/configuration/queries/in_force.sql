-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT ON (m.kind, m.name) m.kind, m.name, m.number, m.content, encode(m.content_hash, 'hex'), m.id
FROM config.member m JOIN config.release r ON r.id = m.release_id
WHERE r.snapshot_number IS NOT NULL AND r.snapshot_number <= $1
ORDER BY m.kind, m.name, r.snapshot_number DESC
LIMIT 10000
