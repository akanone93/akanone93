-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id FROM config.release
WHERE snapshot_number > $1 AND snapshot_number <= $2
ORDER BY snapshot_number
LIMIT 10000
