-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT l.paid, l.key_first, l.key_second, l.id, l.party_id, l.entry
FROM market.listing($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) AS l
LIMIT $10
