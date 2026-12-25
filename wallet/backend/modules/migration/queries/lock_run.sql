-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.state, r.environment, r.prepared_by, r.updates, r.generation, r.paused, r.attempts,
    coalesce(r.failure, ''), coalesce(r.report_hash, ''), array_to_string(r.object_types, ','),
    r.rolling_back, (SELECT count(*) FROM migration.run AS o
        WHERE o.environment = r.environment AND o.state = 'rolled_back')
FROM migration.run AS r WHERE r.id = ANY ($1) ORDER BY r.id FOR UPDATE OF r
