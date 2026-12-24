-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.state = 'approved', r.environment <> 'live' OR migration.proven(r.id),
    r.approved_digest = migration.files_digest(r.id),
    EXISTS (SELECT FROM migration.run AS o WHERE o.state = 'running')
FROM migration.run AS r WHERE r.id = $1
