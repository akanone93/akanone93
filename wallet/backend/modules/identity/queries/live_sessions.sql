-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT id FROM identity.session
WHERE party_id = $1 AND state <> 'ended' AND expires_at > transaction_timestamp()
ORDER BY id LIMIT 1000
