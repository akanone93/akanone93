-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.remind_orders($1, $2, $3)::text AS outcome) SELECT d.outcome FROM done AS d
