-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT public_key = $2 FROM staff.token_key WHERE name = $1 LIMIT 1
