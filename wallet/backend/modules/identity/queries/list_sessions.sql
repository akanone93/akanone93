-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT id, device_id, channel, path, state, end_reason, way, place, created_at, signed_in_at,
    last_token_at, expires_at, ended_at, role, acting_for
FROM identity.session
WHERE party_id = $1 AND ($2::text IS NULL OR state = $2) AND ($3::uuid IS NULL OR id < $3)
ORDER BY id DESC LIMIT $4
