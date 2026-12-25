-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO migration.total (run_id, currency, old_total)
SELECT $1, x.currency, x.amount FROM jsonb_to_recordset($2::text::jsonb) AS x (currency text, amount bigint)
