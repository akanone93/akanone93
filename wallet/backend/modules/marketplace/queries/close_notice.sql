-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.notice SET state = $5
WHERE partner_id = $1 AND kind = $2 AND subject = $3 AND word = $4 AND state = 'waiting'
