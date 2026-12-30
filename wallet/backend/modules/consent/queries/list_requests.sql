-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT consent.request_json(r), r.party_id, r.type, r.state, r.version, r.details, r.reason,
    coalesce(r.file_expires_at <= clock_timestamp(), false), r.deadline_at
FROM consent.request AS r
WHERE ($1::text IS NULL OR r.party_id = $1) AND ($2::text IS NULL OR r.type = $2)
    AND ($3::text IS NULL OR r.state = $3) AND ($4::text IS NULL OR r.id > $4::uuid)
ORDER BY r.id LIMIT $5
