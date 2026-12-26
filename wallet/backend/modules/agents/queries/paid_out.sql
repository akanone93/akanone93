-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.agent, f.period FROM agents.paid_out($1::text::uuid, $2) AS f)
SELECT d.agent, d.period FROM done AS d
