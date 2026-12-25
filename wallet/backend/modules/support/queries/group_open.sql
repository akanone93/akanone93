-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- A shared item stays while one complaint or dispute of it is open.
SELECT EXISTS (SELECT 1 FROM support.complaint AS c
    WHERE c.queue_item = $1 AND NOT c.done)
    OR EXISTS (SELECT 1 FROM support.dispute AS d
    WHERE d.queue_item = $1 AND d.state NOT IN ('decided', 'closed'))
LIMIT 1
