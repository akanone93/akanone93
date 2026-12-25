-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT s.scope FROM market.access_scope AS s
WHERE s.party_id = $1 AND s.partner_id = $2 AND s.ended_at IS NULL
    AND s.exchanged_at IS NOT NULL AND market.serves(s.mini_app_id, ARRAY[s.scope])
LIMIT 6
