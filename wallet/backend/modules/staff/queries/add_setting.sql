-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO staff.setting (number, body) VALUES ($1, $2) ON CONFLICT (number) DO NOTHING
