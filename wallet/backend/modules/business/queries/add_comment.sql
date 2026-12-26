-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT coalesce(business.add_comment($1, $2::text::uuid, $3, $4, $5), -2) AS outcome) SELECT d.outcome FROM done AS d
