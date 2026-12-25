-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT savings.plan_runs($1::text::jsonb, $2) AS answer)
SELECT d.answer FROM done AS d
