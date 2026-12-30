-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO migration.explanation (run_id, difference, cause)
SELECT $1, x.difference, x.cause FROM jsonb_to_recordset($2::text::jsonb) AS x (difference text, cause text)
ON CONFLICT DO NOTHING
