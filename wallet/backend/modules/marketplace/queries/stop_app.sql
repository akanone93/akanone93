-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.mini_app SET stop_reason = $3,
    stoppers = ARRAY(SELECT DISTINCT x FROM unnest(stoppers || ARRAY[$2]) AS x ORDER BY 1)
WHERE id = $1
