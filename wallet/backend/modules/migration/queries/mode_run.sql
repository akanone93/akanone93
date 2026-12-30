-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.use_kind, r.environment, r.state, r.prepared_by FROM migration.run AS r
WHERE r.id = $1 LIMIT 1
