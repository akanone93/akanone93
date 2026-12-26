-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT expires_at, tries < max_tries AND transaction_timestamp() < expires_at
FROM identity.sms_code
WHERE session_id = $1 AND purpose = $2 AND code_hash = $3
    AND used_at IS NULL AND voided_at IS NULL
LIMIT 1
