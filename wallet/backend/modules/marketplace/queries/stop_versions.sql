-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.version SET state = 'stopped', stopped_with_app = true, stoppers = ARRAY[$2]
WHERE mini_app_id = $1 AND state IN ('rolling_out', 'live') RETURNING number
