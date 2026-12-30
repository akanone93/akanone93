-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT consent.record_json(r) FROM consent.record AS r
WHERE r.party_id = $1 AND ($2::text IS NULL OR r.purpose = $2)
    AND ($3::text IS NULL OR r.state = $3) AND ($4::text IS NULL OR r.id > $4)
ORDER BY r.id LIMIT $5
