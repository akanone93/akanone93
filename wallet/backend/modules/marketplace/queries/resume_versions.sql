-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.version SET state = 'rolling_out', stoppers = '{}', resumed_by = $3,
    resumed_second = $4, stopped_with_app = false,
    step_since = date_trunc('milliseconds', transaction_timestamp())
WHERE mini_app_id = $1 AND (number = $2 OR ($2 = 0 AND stopped_with_app))
    AND state = 'stopped' RETURNING number
