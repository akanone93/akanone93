-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.number FROM support.complaint AS o
JOIN support.complaint AS c ON c.id = $1
WHERE o.party_id = c.party_id AND o.category = c.category
    AND o.movement_id IS NOT DISTINCT FROM c.movement_id AND NOT o.done AND o.id <> c.id
LIMIT 1
