-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT t.movement_id, t.party_id, t.currency, t.points FROM market.points_take AS t
WHERE t.state = 'asked' ORDER BY random() LIMIT $1
