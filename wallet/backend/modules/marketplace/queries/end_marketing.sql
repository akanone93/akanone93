-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.marketing SET state = $3
WHERE offer_id = $1 AND party_id = $2 AND state = 'waiting'
