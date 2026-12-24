-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
UPDATE identity.device_key SET guard_state = $2
WHERE thumbprint = $1 AND guard_state = 'waiting' AND ended_at IS NULL
