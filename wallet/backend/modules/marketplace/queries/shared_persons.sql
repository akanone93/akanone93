-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT s.party_id FROM market.access_scope AS s
WHERE s.partner_id = $1 AND s.ended_at IS NULL ORDER BY s.party_id LIMIT 100
