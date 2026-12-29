-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.stop_file($1, $2, $3::int[])::text AS outcome) SELECT d.outcome FROM done AS d
