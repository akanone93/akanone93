-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.id, m.party_id FROM market.mandate AS m
WHERE m.partner_id = $1 AND m.state = 'active' ORDER BY m.id LIMIT 100
