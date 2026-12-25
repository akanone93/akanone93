-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.dispute_money SET state = 'refused'
WHERE dispute_id = $1 AND act = $2 AND round = $3 AND state = 'asked'
