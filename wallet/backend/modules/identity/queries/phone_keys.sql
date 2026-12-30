-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT kind, thumbprint FROM identity.device_key WHERE device_id = $1
ORDER BY added_at LIMIT 100
