-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO migration.rejection (run_id, generation, step, object_type, line, field, reason)
SELECT l.run_id, l.generation, l.step, l.object_type, l.line, 'line', 'batch_failed'
FROM migration.line AS l WHERE l.run_id = $1 AND l.generation = $2 AND l.result IS NULL AND l.taken
ON CONFLICT DO NOTHING
