-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT coalesce(sum(b.payout + b.charge + b.carried_out), 0)::bigint FROM settlement.batch b
WHERE b.counterparty = $1 AND b.currency = $2 AND b.state = 'carried' AND b.carried_into IS NULL
LIMIT 1
