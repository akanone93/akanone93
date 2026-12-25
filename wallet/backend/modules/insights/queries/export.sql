-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT x.booked_on::text, x.entry_id::text, coalesce(p.category, x.category),
    x.direction, x.currency, coalesce(p.amount, x.amount), x.state, x.kind, x.receiver_key
FROM insight.entry AS x
JOIN insight.status AS s ON s.party_id = x.party_id AND s.consent_no = x.consent_no
    AND s.state IN ('building', 'ready')
LEFT JOIN insight.part AS p ON p.entry_id = x.entry_id
WHERE x.party_id = $1 AND x.booked_on >= $2::text::date
ORDER BY x.booked_on, x.entry_id, p.position LIMIT 500000
