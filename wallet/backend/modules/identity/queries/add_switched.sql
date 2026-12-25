-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.session (id, party_id, device_id, key, channel, path, state, way,
    signed_in_at, sign_in_evidence, role, acting_for, switched_from, place, created_at,
    last_token_at, expires_at)
SELECT $1, party_id, device_id, key, channel, path, 'active', way, signed_in_at, sign_in_evidence,
    $3, $4, id, place, transaction_timestamp(), transaction_timestamp(), expires_at
FROM identity.session WHERE id = $2 AND end_reason = 'role_switched'
RETURNING expires_at
