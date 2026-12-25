-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.batch_id, r.amount, r.used, r.release_on <= ($3::text)::date
FROM settlement.reserve_item r
WHERE r.counterparty = $1 AND r.currency = $2 AND r.released_in IS NULL
ORDER BY r.release_on, r.batch_id
LIMIT 5000
