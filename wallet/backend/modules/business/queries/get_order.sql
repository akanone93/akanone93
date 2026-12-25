-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.get_order($1, $2::text::uuid)::text AS outcome) SELECT d.outcome FROM done AS d
