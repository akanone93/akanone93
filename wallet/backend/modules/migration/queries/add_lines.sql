-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO migration.line (run_id, generation, step, object_type, line, key_hash, content_hash, sealed, result, error_code, sum_code, sum_value)
SELECT $1, $2, x.step, x.object_type, x.line, decode(x.key_hash, 'hex'), decode(x.content_hash, 'hex'),
    decode(x.sealed, 'hex'), CASE WHEN x.error_code IS NOT NULL THEN 'rejected' END, x.error_code,
    x.sum_code, x.sum_value
FROM jsonb_to_recordset($3::text::jsonb) AS x (step smallint, object_type text, line integer,
    key_hash text, content_hash text, sealed text, error_code text, sum_code text, sum_value bigint)
