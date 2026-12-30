-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_strip_nulls(jsonb_build_object('batchId', r.batch_id,
    'amount', settlement.money(r.currency, r.amount), 'used', settlement.money(r.currency, r.used),
    'releaseOn', r.release_on::text, 'releasedIn', r.released_in))::text
FROM settlement.reserve_item r WHERE r.batch_id = $1
LIMIT 1
