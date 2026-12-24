-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT r.state, r.environment, r.prepared_by, r.updates, r.generation, r.paused, r.attempts,
    coalesce(r.failure, ''), coalesce(r.report_hash, ''), array_to_string(r.object_types, ',')
FROM migration.run AS r WHERE r.id = ANY ($1) ORDER BY r.id FOR UPDATE
