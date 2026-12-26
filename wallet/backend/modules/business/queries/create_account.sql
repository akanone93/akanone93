-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.create_account($1, $2, $3, $4, $5::text[], $6::text::jsonb) AS outcome)
SELECT d.outcome FROM done AS d
