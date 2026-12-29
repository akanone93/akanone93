-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT e.id, e.run_id, e.reason, e.withdrawn FROM migration.exception AS e
WHERE NOT e.sent ORDER BY e.id
LIMIT 1000
