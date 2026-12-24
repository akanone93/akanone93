-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id, r.title, r.reason, r.state, r.etag, r.snapshot_number, r.effect, r.change_id, to_char(r.effective_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
    ARRAY(SELECT m.id::text FROM config.member m WHERE m.release_id = r.id ORDER BY m.kind, m.name)
FROM config.release r
WHERE r.id IN (SELECT w.release_id FROM config.document_version w WHERE w.id IN (SELECT v.id FROM config.document_version v JOIN config.release r ON r.id = v.release_id
    WHERE ($1::text IS NULL OR v.kind = $1) AND ($2::text IS NULL OR v.name = $2)
        AND ($3::text IS NULL OR r.state = $3) AND ($4::uuid IS NULL OR v.id > $4)
    ORDER BY v.id LIMIT $5))
ORDER BY r.id
LIMIT $5
