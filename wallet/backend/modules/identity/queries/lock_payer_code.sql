-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT party_id, purpose, currency, ceiling, receiver_id, digits_hash, scan_hash, state,
    transaction_timestamp() < expires_at, redeemed_by, redeemed_for::text, redeemed_operation,
    redeemed_movement, redeemed_total
FROM identity.payer_code WHERE approval_id = ANY($1) ORDER BY approval_id FOR UPDATE
