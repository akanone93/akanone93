-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT x.entry_id::text, x.category, x.amount FROM insight.part AS x
JOIN insight.status AS s ON s.party_id = x.party_id AND s.consent_no = x.consent_no
    AND s.state IN ('building', 'ready')
WHERE x.party_id = $1 AND x.entry_id = ANY ($2::text[]::uuid[])
ORDER BY x.entry_id, x.position LIMIT 2000
