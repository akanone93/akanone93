-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT id, name, approval_id FROM identity.passkey
WHERE party_id = $1 AND state = 'active'
ORDER BY added_at, id
LIMIT 100
