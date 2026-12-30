-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.get_order($1, $2::text::uuid) AS o)
SELECT (CASE WHEN f.id IS NULL THEN d.o
    ELSE jsonb_set(d.o, '{order,lineCount}', to_jsonb(f.number)) END)::text AS outcome
FROM done AS d LEFT JOIN business.file f ON f.id = d.o #>> '{order,fileId}'
