-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS MATERIALIZED (SELECT transfer.claim_runs($1::text::date, $2, string_to_array($3, ',')::integer[], $4,
    $5)::text AS v)
SELECT d.v FROM done AS d
