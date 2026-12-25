-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

WITH done AS MATERIALIZED (SELECT transfer.match_claim($1, $2, $3, $4::text::jsonb) AS v)
SELECT v FROM done
