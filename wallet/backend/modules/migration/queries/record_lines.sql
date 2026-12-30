-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE migration.line AS l SET result = x.result, error_code = x.error_code, target = x.target
FROM jsonb_to_recordset($3::text::jsonb) AS x (step smallint, line integer, result text, error_code text, target text)
WHERE l.run_id = $1 AND l.generation = $2 AND l.step = x.step AND l.line = x.line AND l.result IS NULL
