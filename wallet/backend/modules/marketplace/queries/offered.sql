-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT number, state, served, artifact, age_limit, addresses, capabilities, opening_hours, scopes, kind
    FROM market.offered($1, $2)
)
SELECT d.number, d.state, d.served, d.artifact, d.age_limit, d.addresses, d.capabilities, d.opening_hours, d.scopes, d.kind
FROM done AS d
