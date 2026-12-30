-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO migration.mode_balance AS b (run_id, attempt, wallet, currency, after_minor)
SELECT $1, $2, x.wallet, x.currency, x.minor
FROM jsonb_to_recordset($3::text::jsonb) AS x (wallet text, currency text, minor bigint)
ON CONFLICT (run_id, attempt, wallet, currency) DO UPDATE SET after_minor = excluded.after_minor
