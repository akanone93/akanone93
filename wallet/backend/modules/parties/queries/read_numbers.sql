-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT n.register, n.number, n.verified, n.source
FROM party.identity_number AS n WHERE n.party_id = $1 ORDER BY n.register
LIMIT 50
