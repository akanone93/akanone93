-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT w.number, w.state, w.share_ppm FROM migration.wave AS w WHERE w.number > $1
ORDER BY w.number LIMIT $2
