-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT state, party_id, device_id, path, phone, expires_at, expires_at > transaction_timestamp()
FROM identity.session WHERE id = $1
LIMIT 1
