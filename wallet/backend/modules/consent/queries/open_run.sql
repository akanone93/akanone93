-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT k.outcome, k.run_id FROM consent.open_run($1, $2) AS k)
SELECT d.outcome, d.run_id FROM done AS d
