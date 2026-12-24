-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT n.register, n.number FROM party.identity_number AS n
WHERE n.party_id = $1 AND NOT EXISTS (SELECT FROM party.identity_number AS s
    WHERE s.party_id = $2 AND s.register = n.register)
ORDER BY n.register LIMIT 100
