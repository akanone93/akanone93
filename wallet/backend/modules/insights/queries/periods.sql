-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT x.budget_id::text, x.start_date::text, x.base, x.carried, x.alerted_80,
    x.alerted_100
FROM insight.budget_period AS x
JOIN insight.budget AS b ON b.id = x.budget_id AND b.party_id = x.party_id
JOIN insight.status AS s ON s.party_id = x.party_id AND s.consent_no = x.consent_no
    AND s.state IN ('building', 'ready')
WHERE x.party_id = $1 ORDER BY b.state = 'ended', x.budget_id, x.start_date DESC LIMIT 5000
