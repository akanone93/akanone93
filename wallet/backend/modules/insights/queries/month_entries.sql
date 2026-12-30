-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT x.entry_id::text, x.category, x.source, x.currency, x.amount, x.direction,
    x.booked_on::text, x.kind, x.receiver_key, x.etag, x.state
FROM insight.entry AS x
JOIN insight.status AS s ON s.party_id = x.party_id AND s.consent_no = x.consent_no
    AND s.state IN ('building', 'ready')
WHERE x.party_id = $1 AND x.booked_on BETWEEN $2::text::date AND $3::text::date
    AND ($4::text IS NULL OR x.category = $4) AND ($5::text IS NULL OR x.receiver_key = $5)
    AND ($6::text IS NULL OR (x.booked_on, x.entry_id) < ($6::text::date, $7::text::uuid))
ORDER BY x.booked_on DESC, x.entry_id DESC LIMIT $8
