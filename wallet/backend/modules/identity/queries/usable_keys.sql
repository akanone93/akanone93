-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- A key counts only after the guard has entered it.
SELECT kind, public_key, thumbprint FROM identity.device_key
WHERE device_id = $1 AND ended_at IS NULL AND guard_state = 'entered'
LIMIT 2
