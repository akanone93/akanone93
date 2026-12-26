-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.party_id FROM business.member m
WHERE m.account_id = $1 AND m.relation_id IS NULL AND m.state = 'active' ORDER BY m.party_id
LIMIT 100
