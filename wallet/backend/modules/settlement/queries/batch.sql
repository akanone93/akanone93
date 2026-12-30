-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT settlement.batch_json(b)::text, b.decided_by, b.pay_to, b.destination_id, b.money_step,
    (SELECT settlement.instant(p.cut_at) FROM settlement.batch p WHERE p.counterparty = b.counterparty
        AND p.currency = b.currency AND p.number = b.number - 1)
FROM settlement.batch b WHERE b.id = $1
LIMIT 1
