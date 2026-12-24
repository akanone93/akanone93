-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT v.release_id, v.kind, v.name, v.number, v.schema_version, v.content, encode(v.content_hash, 'hex'),
    v.base_version, v.created_by, v.reason, r.state, r.etag
FROM config.document_version v JOIN config.release r ON r.id = v.release_id
WHERE v.id = $1
LIMIT 1
