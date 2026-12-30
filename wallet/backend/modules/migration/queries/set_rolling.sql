-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.run SET rolling_back = $2, paused = false WHERE id = $1
