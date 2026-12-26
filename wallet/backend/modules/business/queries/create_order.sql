-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.create_order($1::text::jsonb)::text AS outcome) SELECT d.outcome FROM done AS d
