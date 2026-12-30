-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT risk.add_entry($1, $2, $3, coalesce($4, transaction_timestamp()), $5, $6) AS word)
SELECT d.word FROM done AS d
