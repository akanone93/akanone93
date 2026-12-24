-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Live: inside its lifetime. Fresh: a token was made within the idle time.
SELECT party_id, device_id, key, state, end_reason, way, role, acting_for,
    expires_at > transaction_timestamp(),
    coalesce(last_token_at >= transaction_timestamp() - make_interval(secs => $2::integer), false)
FROM identity.session WHERE id = $1
LIMIT 1
