-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT coalesce(g.got - g.given, m.received)
FROM movement.movement AS m LEFT JOIN movement.given_back AS g ON g.original_id = m.id
WHERE m.id = $1
LIMIT 1
