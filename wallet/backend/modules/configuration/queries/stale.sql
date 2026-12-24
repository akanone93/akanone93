-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.kind, m.name,
    EXISTS (SELECT FROM config.member o JOIN config.release r ON r.id = o.release_id
        WHERE o.kind = m.kind AND o.name = m.name AND r.state = 'scheduled' AND r.id <> m.release_id),
    m.base_version IS DISTINCT FROM (SELECT v.id FROM config.document_version v
        JOIN config.release r ON r.id = v.release_id
        WHERE v.kind = m.kind AND v.name = m.name AND r.snapshot_number IS NOT NULL
        ORDER BY v.number DESC LIMIT 1)
FROM config.member m WHERE m.release_id = $1
ORDER BY m.kind, m.name
LIMIT 1000
