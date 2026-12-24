-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.payer_code (approval_id, party_id, purpose, currency, ceiling, receiver_id,
    content_hash, nonce, digits, digits_hash, scan_hash, max_tries, expires_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12,
    transaction_timestamp() + make_interval(secs => $13::integer))
RETURNING expires_at
