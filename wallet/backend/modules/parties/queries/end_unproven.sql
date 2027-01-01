-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH done AS MATERIALIZED (
    SELECT e.party, e.kind FROM party.end_unproven($1) AS e
)
SELECT d.party, d.kind FROM done AS d
