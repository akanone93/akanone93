-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.session SET way = 'pin', sign_in_evidence = $2,
    token_no = token_no + 1, last_token_at = transaction_timestamp()
WHERE id = $1 AND channel = 'ussd' AND state = 'active' AND way = 'none'
    AND transaction_timestamp() < expires_at
RETURNING true
