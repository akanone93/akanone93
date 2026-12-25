-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.version SET state = 'stopped', stopped_with_app = false,
    stoppers = ARRAY(SELECT DISTINCT x FROM unnest(stoppers || ARRAY[$3]) AS x ORDER BY 1)
WHERE mini_app_id = $1 AND number = $2 AND state IN ('rolling_out', 'live', 'stopped')
