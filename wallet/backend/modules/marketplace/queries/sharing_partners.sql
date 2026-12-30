-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT DISTINCT s.partner_id FROM market.access_scope AS s
WHERE s.party_id = $1 AND s.ended_at IS NULL ORDER BY s.partner_id LIMIT 100
