-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (SELECT business.party_changed($1, $2)::text AS outcome)
SELECT coalesce(d.outcome, '') FROM done AS d
