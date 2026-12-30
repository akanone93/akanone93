-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.rescreen (list, version) VALUES ($1, $2)
ON CONFLICT DO NOTHING
