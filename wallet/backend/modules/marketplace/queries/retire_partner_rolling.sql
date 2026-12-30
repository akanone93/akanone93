-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.version SET state = 'stopped', stoppers = ARRAY[$2]
WHERE mini_app_id IN (SELECT a.id FROM market.mini_app AS a WHERE a.partner_id = $1)
    AND state = 'rolling_out'
