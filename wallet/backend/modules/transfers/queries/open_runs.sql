-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS MATERIALIZED (SELECT transfer.open_runs($1::text::date, $2, $3, string_to_array($4, ',')::date[], $5)::text AS v)
SELECT d.v FROM done AS d
