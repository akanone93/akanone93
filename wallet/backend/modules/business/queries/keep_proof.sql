-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.keep_proof($1, $2::text::uuid, $3, $4, $5)::text AS outcome) SELECT d.outcome FROM done AS d
