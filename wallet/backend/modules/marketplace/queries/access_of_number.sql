-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.party_id FROM market.access AS a WHERE a.partner_id = $1 AND a.customer_no = $2
LIMIT 1
