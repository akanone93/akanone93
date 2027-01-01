-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE market.review_item SET state = 'queued' WHERE partner_id = $1 AND state = 'waiting'
