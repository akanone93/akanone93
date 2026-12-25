-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT i.target FROM migration.imported AS i
WHERE i.environment = $1 AND i.object_type IN ('person', 'organisation')
    AND NOT i.removed AND i.target = ANY (string_to_array($2, ','))
LIMIT 100000000
