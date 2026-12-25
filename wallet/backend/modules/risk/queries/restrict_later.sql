-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.restrict_due (party) VALUES ($1)
ON CONFLICT (party) DO UPDATE SET done = false
