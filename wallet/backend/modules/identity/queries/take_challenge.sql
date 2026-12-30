-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.challenge SET used_at = transaction_timestamp()
WHERE number_hash = $1 AND session_id = $2 AND used_at IS NULL
    AND transaction_timestamp() < expires_at
RETURNING true
