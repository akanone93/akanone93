-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.party_id FROM support.call AS c
WHERE c.id = $1 AND c.staff_id = $2 AND c.open_until > transaction_timestamp()
LIMIT 1
