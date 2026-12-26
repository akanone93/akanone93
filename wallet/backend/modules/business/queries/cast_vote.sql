-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.cast_vote($1, $2::text::uuid, $3, $4, $5, $6, $7, $8, $9::text::date, $10)::text AS outcome) SELECT d.outcome FROM done AS d
