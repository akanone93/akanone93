-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT FROM migration.imported AS i JOIN migration.run AS r ON r.id = i.run_id
    WHERE i.environment = 'live' AND i.object_type IN ('person', 'organisation') AND i.target = $1
        AND NOT i.removed AND NOT r.rolling_back AND r.state IN ('compared', 'accepted', 'finished'))
LIMIT 1
