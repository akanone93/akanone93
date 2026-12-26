-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.id, m.partner_id FROM market.mandate AS m
WHERE m.party_id = $1 AND m.state = 'active' ORDER BY m.id LIMIT 100
