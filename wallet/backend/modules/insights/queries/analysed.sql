-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.party_id FROM insight.status AS s
WHERE s.party_id > $1 AND s.state = 'ready'
ORDER BY s.party_id LIMIT $2
