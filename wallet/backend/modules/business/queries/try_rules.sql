-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.try_rules($1, $2::text::jsonb, $3::text::jsonb, $4)::text AS outcome) SELECT d.outcome FROM done AS d
