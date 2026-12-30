-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT EXISTS (
    SELECT 1 FROM movement.movement
    WHERE source = $1 AND destination = $2 AND state = 'completed'
)
LIMIT 1
