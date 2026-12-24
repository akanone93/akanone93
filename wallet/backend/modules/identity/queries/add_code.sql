-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.sms_code
    (session_id, purpose, number_hash, code_hash, max_tries, made_at, expires_at)
VALUES ($1, $2, $3, $4, $5, transaction_timestamp(),
    transaction_timestamp() + make_interval(secs => $6::integer))
RETURNING expires_at
