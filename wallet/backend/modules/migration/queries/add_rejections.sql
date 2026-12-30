-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO migration.rejection (run_id, generation, step, object_type, line, field, reason)
SELECT $1, $2, x.step, x.object_type, x.line, x.field, x.reason
FROM jsonb_to_recordset($3::text::jsonb) AS x (step smallint, object_type text, line integer, field text, reason text)
ON CONFLICT DO NOTHING
