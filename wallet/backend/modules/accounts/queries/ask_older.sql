-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO accounts.older (link) VALUES ($1) ON CONFLICT (link) DO NOTHING
