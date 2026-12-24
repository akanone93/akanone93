-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT v.id, v.release_id, v.kind, v.name, v.number, v.schema_version, v.content,
    encode(v.content_hash, 'hex'), v.base_version, v.created_by, v.reason, r.state, r.etag
FROM config.document_version v JOIN config.release r ON r.id = v.release_id
WHERE v.id IN (SELECT v.id FROM config.document_version v JOIN config.release r ON r.id = v.release_id
    WHERE ($1::text IS NULL OR v.kind = $1) AND ($2::text IS NULL OR v.name = $2)
        AND ($3::text IS NULL OR r.state = $3) AND ($4::uuid IS NULL OR v.id > $4)
    ORDER BY v.id LIMIT $5)
ORDER BY v.id
LIMIT $5
