-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO settlement.batch (id, number, counterparty, currency, agreement_id, agreement_version,
    party_id, account_id, seq_from, seq_to, state)
SELECT $1, coalesce(p.number, 0) + 1, c.counterparty, c.currency, c.agreement_id, $4,
    c.party_id, c.account_id, coalesce(p.seq_to + 1, 1), coalesce(p.seq_to, 0), 'open'
FROM settlement.counterparty c
LEFT JOIN LATERAL (SELECT b.number, b.seq_to FROM settlement.batch b
    WHERE b.counterparty = c.counterparty AND b.currency = c.currency
    ORDER BY b.number DESC LIMIT 1) AS p ON true
WHERE c.counterparty = $2 AND c.currency = $3
