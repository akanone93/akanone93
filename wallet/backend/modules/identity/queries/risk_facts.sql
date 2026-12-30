-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT d.assurance, d.trusted_at,
    (SELECT s.kind FROM identity.signal AS s WHERE s.party_id = $1 ORDER BY s.id DESC LIMIT 1)
FROM (SELECT) AS one
LEFT JOIN identity.device AS d ON d.id = $2 AND d.party_id = $1
LIMIT 1
