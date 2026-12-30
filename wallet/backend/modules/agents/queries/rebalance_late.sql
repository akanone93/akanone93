-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f AS got FROM agents.rebalance_late($1::text::uuid, $2, $3, $4) AS f)
SELECT d.got FROM done AS d
