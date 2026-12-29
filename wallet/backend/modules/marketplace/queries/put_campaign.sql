-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.outcome, f.state FROM market.put_campaign($1, $2, $3, $4, ($5::text)::jsonb, $6, $7) AS f)
SELECT d.outcome, d.state FROM done AS d
