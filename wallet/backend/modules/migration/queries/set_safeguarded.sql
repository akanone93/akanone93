-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE migration.total AS t SET safeguarded = (SELECT x.amount
    FROM jsonb_to_recordset($2::text::jsonb) AS x (currency text, amount bigint) WHERE x.currency = t.currency)
WHERE t.run_id = $1
