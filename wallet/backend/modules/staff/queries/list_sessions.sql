-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.id, s.person_id, s.credential_id, p.place, s.network, s.started_at, s.last_seen_at, s.ends_at,
    s.ended_at IS NULL, s.browser_key
FROM staff.session AS s JOIN staff.person AS p ON p.id = s.person_id
WHERE s.person_id = $1 AND s.ended_at IS NULL AND s.id > $2
    AND s.ends_at > transaction_timestamp()
    AND s.started_at + $4::integer * interval '1 second' > transaction_timestamp()
    AND s.last_seen_at + $5::integer * interval '1 second' > transaction_timestamp()
ORDER BY s.id LIMIT $3
