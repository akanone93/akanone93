-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, change_id, state FROM config.release
WHERE change_id IS NOT NULL AND state IN ('checked', 'approved', 'scheduled')
ORDER BY id
LIMIT 100
