-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.reset_administrator($1, $2, $3, $4, $5, '[]'::jsonb, $6)::text AS outcome)
SELECT d.outcome FROM done AS d
