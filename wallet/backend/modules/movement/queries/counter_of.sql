-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT c.receiving, c.actor, c.agent
FROM movement.counter AS c
WHERE c.quote_id = $1
LIMIT 2
