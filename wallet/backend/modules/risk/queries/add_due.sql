-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.screen_due (party, cause) VALUES ($1, $2)
ON CONFLICT (party) DO UPDATE SET cause = excluded.cause, done = false
