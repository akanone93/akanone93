-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT coalesce(sum(r.amount - r.used), 0)::bigint FROM settlement.reserve_item r
WHERE r.counterparty = $1 AND r.released_in IS NULL
LIMIT 1
