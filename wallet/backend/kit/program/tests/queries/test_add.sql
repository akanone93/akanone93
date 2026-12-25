-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO {module}.voucher (key, item) VALUES ($1, $2) ON CONFLICT (key) DO NOTHING
