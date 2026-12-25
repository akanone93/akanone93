-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT FROM migration.run AS r JOIN migration.run AS o
    ON o.environment = r.environment AND o.started_at > r.started_at AND o.state <> 'rolled_back'
    WHERE r.id = $1)
LIMIT 1
