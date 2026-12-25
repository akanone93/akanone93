-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT x.id::text, x.category, x.currency, x.amount, x.period, x.start_day,
    x.from_date::text, x.to_date::text, x.carry_over, x.state, x.created_on::text, x.etag
FROM insight.budget AS x
JOIN insight.status AS s ON s.party_id = x.party_id AND s.consent_no = x.consent_no
    AND s.state IN ('building', 'ready')
WHERE x.party_id = $1 AND x.state <> 'ended'
ORDER BY x.created_on, x.id LIMIT 50
