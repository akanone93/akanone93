-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.remove_supplier($1, $2::text::uuid, $3) AS outcome) SELECT d.outcome FROM done AS d
