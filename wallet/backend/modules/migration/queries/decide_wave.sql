-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO migration.wave_decision (wave, action, by_staff, second_staff, role)
VALUES ($1, $2, $3, $4, $5)
