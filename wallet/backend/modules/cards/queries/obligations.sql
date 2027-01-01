-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT 'hold', c.id FROM cards.authorisation AS a JOIN cards.card AS c ON c.id = a.card_id
WHERE c.holder = $1 AND a.state IN ('deciding', 'held')
UNION ALL SELECT 'debt', d.card_id FROM cards.debt AS d WHERE d.holder = $1 AND d.state = 'open'
UNION ALL SELECT 'dispute', c.id FROM cards.dispute AS p JOIN cards.card AS c ON c.id = p.card_id
WHERE c.holder = $1 AND (p.state IN ('raised', 'with_processor', 'evidence_needed')
    OR (p.credit <> 'none' AND p.back = 'none' AND p.state <> 'won'))
UNION ALL SELECT 'cash', o.id::text FROM cards.cash_order AS o
WHERE o.party_id = $1 AND o.money <> 'done'
ORDER BY 1, 2 LIMIT 500
