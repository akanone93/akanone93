-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT id, code_hash, number_hash,
    tries < max_tries AND transaction_timestamp() < expires_at
FROM identity.sms_code
WHERE session_id = ANY($1) AND purpose = 'phone_change' AND used_at IS NULL AND voided_at IS NULL
ORDER BY session_id
FOR UPDATE
