-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT ledger.start_proof($1, $2::text::date, $3::text::date) AS number)
SELECT d.number FROM done AS d
