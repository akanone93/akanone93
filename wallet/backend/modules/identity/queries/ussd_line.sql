-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT key FROM identity.session
WHERE party_id = $1 AND channel = 'ussd' AND state = 'active'
    AND transaction_timestamp() < expires_at
LIMIT 1
