-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT g.mandate, g.media FROM business.get_mandate($1, $2::text::uuid) AS g) SELECT d.mandate, d.media FROM done AS d
