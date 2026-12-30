-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.state, m.attempt FROM migration.mode_change AS m WHERE m.run_id = $1 LIMIT 1
