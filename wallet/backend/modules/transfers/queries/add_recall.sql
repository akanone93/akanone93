-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS MATERIALIZED (SELECT transfer.add_recall($1::text::uuid, $2, $3, $4, $5, $6) AS v)
SELECT d.v FROM done AS d
