-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.id, p.party_id, p.state FROM market.mini_app AS a
JOIN market.partner AS p ON p.id = a.partner_id WHERE a.id = $1
LIMIT 1
