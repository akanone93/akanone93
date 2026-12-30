-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO migration.exception (id, run_id, generation, reason, withdrawn, sent)
SELECT x.id, $1, $2, x.reason, false, false FROM jsonb_to_recordset($3::text::jsonb) AS x (id text, reason text)
ON CONFLICT (id) DO UPDATE SET withdrawn = false, sent = false WHERE migration.exception.withdrawn
