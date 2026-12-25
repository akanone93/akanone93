-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT public_key = $2 FROM identity.token_key WHERE name = $1 LIMIT 1
