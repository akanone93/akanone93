-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO migration.control (run_id, code, value)
SELECT $1, x.code, x.value FROM jsonb_to_recordset($2::text::jsonb) AS x (code text, value bigint)
