-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT kind FROM identity.device_key
WHERE thumbprint = $1 AND device_id = $2 AND ended_at IS NOT NULL
LIMIT 1
