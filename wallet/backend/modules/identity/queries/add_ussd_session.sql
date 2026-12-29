-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.session
    (id, party_id, channel, path, state, key, way, signed_in_at, expires_at)
VALUES ($1, $2, 'ussd', 'ussd', 'active', $3, 'none', transaction_timestamp(),
    transaction_timestamp() + make_interval(secs => $4::integer))
ON CONFLICT (key) WHERE channel = 'ussd' DO NOTHING
RETURNING expires_at
