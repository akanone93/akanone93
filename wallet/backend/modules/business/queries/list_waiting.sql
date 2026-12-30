-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.list_waiting($1, $2, $3::text::date, $4::text::uuid, $5)::text AS outcome) SELECT d.outcome FROM done AS d
