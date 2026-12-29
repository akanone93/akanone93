-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT max(c.open_until) FROM support.call AS c
WHERE c.party_id = $1 AND c.direction = 'out' AND c.open_until > transaction_timestamp()
LIMIT 1
