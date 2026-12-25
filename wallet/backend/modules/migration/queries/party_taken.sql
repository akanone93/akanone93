-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT EXISTS (SELECT FROM migration.match AS m
    WHERE m.run_id = $1 AND m.generation = $2 AND m.state = 'linked' AND m.party_id = $3)
    OR EXISTS (SELECT FROM migration.imported AS i JOIN migration.run AS r ON r.environment = i.environment
    WHERE r.id = $1 AND i.object_type IN ('person', 'organisation') AND i.target = $3 AND NOT i.removed)
LIMIT 1
