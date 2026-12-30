-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.session (id, party_id, device_id, channel, path, phone, expires_at)
VALUES ($1, $2, $3, 'app', $4, $5, transaction_timestamp() + make_interval(secs => $6::integer))
RETURNING expires_at
