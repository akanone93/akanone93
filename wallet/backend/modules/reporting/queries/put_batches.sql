-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.warehouse_batch (day, data_set, schema_version, content, sha256,
    row_count, state)
SELECT $1::text::date, b.data_set, b.schema_version, convert_to(b.content, 'UTF8'),
    sha256(convert_to(b.content, 'UTF8')), b.row_count, 'queued'
FROM jsonb_to_recordset($2::text::jsonb)
    AS b (data_set text, schema_version integer, content text, row_count bigint)
ON CONFLICT (day, data_set, schema_version) DO NOTHING
