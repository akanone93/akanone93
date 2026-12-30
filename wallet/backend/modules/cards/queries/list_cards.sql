-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT to_jsonb(c)::text FROM cards.card AS c
WHERE c.id IN (SELECT h.id FROM cards.card AS h WHERE h.holder = $1
    UNION SELECT g.id FROM cards.card AS g WHERE g.controller = $1)
    AND c.id > $2
ORDER BY c.id LIMIT $3
