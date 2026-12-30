-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT savings.propose_rules($1, $2, $3::text::jsonb, decode($4, 'hex'), $5) AS outcome)
SELECT d.outcome FROM done AS d
