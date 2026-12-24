-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT t.currency, migration.posted($1, t.currency), t.old_total FROM migration.total AS t
WHERE t.run_id = $1 ORDER BY t.currency
LIMIT 100000
