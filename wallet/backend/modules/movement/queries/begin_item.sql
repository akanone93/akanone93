-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
WITH begun AS MATERIALIZED (
    SELECT b.fits, b.leaf, b.movement_type, b.destination, b.reference, b.party, b.source,
        b.currency, b.amount
    FROM movement.begin_item($1, $2) AS b
)
SELECT g.fits, g.leaf, g.movement_type, g.destination, g.reference, g.party, g.source, g.currency,
    g.amount
FROM begun AS g
