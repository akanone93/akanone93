-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
SELECT name, public_key, ended_at IS NOT NULL FROM identity.token_key ORDER BY name LIMIT 1000
