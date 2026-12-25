-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.id, c.number, c.state, c.level, c.due, c.done, c.opened_by
FROM support.complaint AS c
WHERE c.owner = $1 AND (c.done > $2 OR (c.done = $2 AND c.id < $3))
ORDER BY c.done, c.id DESC LIMIT 101
