-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.version SET
    stoppers = ARRAY(SELECT DISTINCT x FROM unnest(stoppers || ARRAY[$2]) AS x ORDER BY 1)
WHERE mini_app_id = $1 AND state = 'stopped' AND stopped_with_app
