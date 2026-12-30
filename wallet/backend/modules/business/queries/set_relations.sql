-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.set_relations($1, $2::text[], $3::text[])::text AS outcome)
SELECT coalesce(d.outcome, '') FROM done AS d
