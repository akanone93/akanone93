-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT count(*) FROM cards.card AS c
WHERE c.holder = $1 AND c.state NOT IN ('replaced', 'cancelled', 'expired')
    AND NOT EXISTS (SELECT 1 FROM cards.card AS o
        WHERE o.id = c.replaces_id AND o.state NOT IN ('replaced', 'cancelled', 'expired'))
LIMIT 1
