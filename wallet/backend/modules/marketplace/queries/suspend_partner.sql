-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.partner SET state = 'suspended', changed_by = $2, changed_second = $3,
    reason_code = $4,
    stoppers = ARRAY(SELECT DISTINCT x FROM unnest(stoppers || ($5::text[])) AS x ORDER BY 1)
WHERE id = $1 AND state IN ('active', 'suspended')
