-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.put_lines($1, $2::text::jsonb, $3, $4) AS outcome) SELECT d.outcome FROM done AS d
