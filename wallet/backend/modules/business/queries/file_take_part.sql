-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.take_part($1::text::jsonb, $2)::text AS outcome) SELECT d.outcome FROM done AS d
