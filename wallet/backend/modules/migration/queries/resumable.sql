-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT r.id FROM migration.run AS r WHERE r.state IN ('approved', 'running') AND NOT r.paused AND NOT r.rolling_back ORDER BY r.id
LIMIT 100000
