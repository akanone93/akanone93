-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT id, device_id, channel, path, state, end_reason, way, place, created_at, signed_in_at,
    last_token_at, expires_at, ended_at, role, acting_for
FROM identity.session WHERE id = $1
LIMIT 1
