-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT x.booked_on::text FROM insight.entry AS x
JOIN insight.status AS s ON s.party_id = x.party_id AND s.consent_no = x.consent_no
    AND s.state IN ('building', 'ready')
WHERE x.party_id = $1 ORDER BY x.booked_on LIMIT 1
