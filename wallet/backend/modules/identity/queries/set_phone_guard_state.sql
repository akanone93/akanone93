-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.device_key SET guard_state = $2
WHERE device_id = $1 AND ended_at IS NULL AND guard_state = 'waiting'
