-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT e.entry_id::text, e.category, e.source, e.currency, e.amount, e.direction,
    e.booked_on::text, e.kind, e.receiver_key, e.etag, e.state
FROM insight.entry AS e
JOIN insight.status AS s ON s.party_id = e.party_id AND s.consent_no = e.consent_no
    AND s.state IN ('building', 'ready')
WHERE e.party_id = $1 AND e.entry_id = $2::text::uuid LIMIT 1
