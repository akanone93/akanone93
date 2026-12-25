-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Only a running sign-in becomes a session, so two requests cannot both win.
UPDATE identity.session SET state = 'active', way = $2, key = $3, signed_in_at = transaction_timestamp(),
    sign_in_evidence = $4, token_no = 1, last_token_at = transaction_timestamp(), phone = NULL,
    expires_at = transaction_timestamp() + make_interval(secs => $5::integer)
WHERE id = $1 AND state = 'starting' AND transaction_timestamp() < expires_at
RETURNING created_at, signed_in_at, expires_at
