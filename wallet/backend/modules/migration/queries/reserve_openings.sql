-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO migration.opening (environment, wallet_id, run_id, currency, amount, held, posted)
SELECT DISTINCT ON (x.wallet) $1, x.wallet, $2, x.currency, x.amount, x.held, x.amount = 0
FROM jsonb_to_recordset($3::text::jsonb) AS x (wallet text, currency text, amount bigint, held bigint)
ORDER BY x.wallet
ON CONFLICT DO NOTHING
