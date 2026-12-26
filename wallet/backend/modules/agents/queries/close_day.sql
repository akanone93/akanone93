-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT f.outcome, f.answer FROM agents.close_day($1, $2::text::date, $3, $4) AS f)
SELECT d.outcome, d.answer FROM done AS d
