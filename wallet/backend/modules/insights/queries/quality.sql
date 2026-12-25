-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*), count(*) FILTER (WHERE e.source = 'customer')
FROM insight.entry AS e
JOIN insight.status AS s ON s.party_id = e.party_id AND s.consent_no = e.consent_no
    AND s.state IN ('building', 'ready')
LIMIT 1
