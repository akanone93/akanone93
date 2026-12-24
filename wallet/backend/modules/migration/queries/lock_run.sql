-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.state, r.environment, r.prepared_by, r.updates, r.generation, r.checkpoint,
    coalesce(r.failure, 0), r.use_kind, array_to_string(r.object_types, ',')
FROM migration.run AS r WHERE r.id = $1 FOR UPDATE
