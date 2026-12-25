-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS MATERIALIZED (SELECT transfer.add_split($1::text::jsonb, $2, $3) AS v)
SELECT d.v FROM done AS d
