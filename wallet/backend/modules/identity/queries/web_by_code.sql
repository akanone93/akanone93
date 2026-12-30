-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT w.session_id, s.expires_at
FROM identity.web_sign_in AS w JOIN identity.session AS s ON s.id = w.session_id
WHERE w.code_hash = $1 AND w.party_id IS NULL AND transaction_timestamp() < w.code_expires_at
    AND s.state = 'starting' AND transaction_timestamp() < s.expires_at
LIMIT 1
