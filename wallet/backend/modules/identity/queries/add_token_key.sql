-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.token_key (name, public_key) VALUES ($1, $2)
ON CONFLICT (name) DO NOTHING
