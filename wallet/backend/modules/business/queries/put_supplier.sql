-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.put_supplier($1, $2::text::uuid, $3, $4, $5, $6, $7, $8)::text AS outcome) SELECT d.outcome FROM done AS d
