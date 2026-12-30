-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT DISTINCT a.party_id FROM identity.ended AS e
JOIN identity.access AS a ON a.party_id = e.subject::uuid AND a.state = 'open'
WHERE e.kind = 'person' AND e.at > transaction_timestamp() - interval '10 minutes'
ORDER BY a.party_id LIMIT 10000
