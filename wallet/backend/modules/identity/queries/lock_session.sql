-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT state, expires_at > transaction_timestamp()
FROM identity.session WHERE id = ANY($1) ORDER BY id FOR UPDATE
