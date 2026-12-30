-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT party_id, public_key, sign_count FROM identity.passkey
WHERE id = $1 AND state = 'active'
LIMIT 1
