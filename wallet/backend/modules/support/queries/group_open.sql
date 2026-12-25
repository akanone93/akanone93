-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT 1 FROM support.complaint AS c
    WHERE c.queue_item = $1 AND NOT c.done)
LIMIT 1
