-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT savings.open_vote($1, $2, $3, $4, $5, $6::text::jsonb, $7, $8) AS outcome)
SELECT d.outcome FROM done AS d
