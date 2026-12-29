-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT o.state FROM business.orders o JOIN business.technical_user t
    ON t.account_id = o.account_id AND t.party_id = o.creator_id AND t.state = 'active'
    WHERE o.id = $1::text::uuid AND o.creator_id = $2 LIMIT 1
