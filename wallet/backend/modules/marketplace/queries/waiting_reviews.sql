-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.partner_id, r.party_id FROM market.review_item AS r
WHERE r.state = 'waiting' ORDER BY r.since, r.partner_id LIMIT $1
