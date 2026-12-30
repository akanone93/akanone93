-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.order_facts($1, $2::text::uuid, $3, $4::text::date)::text AS outcome) SELECT d.outcome FROM done AS d
