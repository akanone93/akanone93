-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- A code that was used or voided is found too, so that it is never made again with new tries.
SELECT expires_at, used_at IS NULL AND voided_at IS NULL AND tries < max_tries
    AND transaction_timestamp() < expires_at
FROM identity.sms_code
WHERE session_id = $1 AND purpose = $2 AND code_hash = $3
LIMIT 1
