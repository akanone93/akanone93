-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT id FROM identity.session
WHERE party_id = $1 AND channel = 'ussd' AND state <> 'ended'
ORDER BY id
LIMIT 10
