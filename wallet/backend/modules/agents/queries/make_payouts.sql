-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f AS got FROM agents.make_payouts(agents.local_date($1, $2), $3) AS f)
SELECT d.got FROM done AS d
