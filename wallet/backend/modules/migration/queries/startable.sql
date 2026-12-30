-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT EXISTS (SELECT FROM migration.run AS o WHERE o.state = 'running' AND o.id <> r.id),
    migration.proven(r.id), coalesce(r.approved_digest = migration.files_digest(r.id), false)
FROM migration.run AS r WHERE r.id = $1
LIMIT 1
