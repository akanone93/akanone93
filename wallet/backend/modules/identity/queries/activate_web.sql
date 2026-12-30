-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.session SET state = 'active', party_id = $2, way = $3, key = $4,
    signed_in_at = transaction_timestamp(), sign_in_evidence = $5, token_no = 1,
    last_token_at = transaction_timestamp(),
    expires_at = transaction_timestamp() + make_interval(secs => $6::integer)
WHERE id = $1 AND state = 'starting' AND transaction_timestamp() < expires_at
RETURNING created_at, signed_in_at, expires_at
