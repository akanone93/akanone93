-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.version SET state = 'retired'
WHERE mini_app_id IN (SELECT a.id FROM market.mini_app AS a WHERE a.partner_id = $1)
    AND state IN ('live', 'stopped') RETURNING mini_app_id, number
