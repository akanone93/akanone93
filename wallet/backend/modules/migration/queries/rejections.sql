-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT e.step, e.object_type, e.line, e.field, e.reason
FROM migration.rejection AS e JOIN migration.run AS r ON r.id = e.run_id AND r.generation = e.generation
WHERE e.run_id = $1 AND (e.step, e.line, e.field, e.reason) > ($2, $3, $4, $5)
ORDER BY e.step, e.line, e.field, e.reason LIMIT $6
