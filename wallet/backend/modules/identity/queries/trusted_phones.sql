-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT id FROM identity.device WHERE party_id = $1 AND state = 'trusted'
ORDER BY id LIMIT 10
