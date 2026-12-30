-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS MATERIALIZED (SELECT transfer.set_schedule($1, $2, $3, $4, $5::text::date + $6::integer)::text AS v)
SELECT d.v FROM done AS d
