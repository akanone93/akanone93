-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.movement, f.outlet FROM agents.handover_unanswered($1, $2) AS f)
SELECT d.movement, d.outlet FROM done AS d
