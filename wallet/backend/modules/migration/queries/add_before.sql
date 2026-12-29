-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO migration.mode_balance (run_id, attempt, wallet, currency, before_minor)
SELECT $1, $2, x.wallet, x.currency, x.minor
FROM jsonb_to_recordset($3::text::jsonb) AS x (wallet text, currency text, minor bigint)
