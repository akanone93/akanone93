-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_strip_nulls(jsonb_build_object('accountSeq', l.account_seq::text,
    'movementId', l.movement_id, 'relatesTo', l.relates_to,
    'kind', 'SETTLEMENT_LINE_KIND_' || upper(l.kind), 'reference', l.reference,
    'orderReference', l.order_reference, 'shopId', l.shop_id,
    'gross', settlement.money(b.currency, l.gross), 'fee', settlement.money(b.currency, l.fee),
    'tax', settlement.money(b.currency, l.tax), 'net', settlement.money(b.currency, l.net),
    'commission', CASE WHEN l.commission IS NOT NULL
        THEN settlement.money(b.currency, l.commission) END))::text, l.account_seq
FROM settlement.batch_line l JOIN settlement.batch b ON b.id = l.batch_id
WHERE l.batch_id = $1 AND l.account_seq > $2
ORDER BY l.account_seq LIMIT $3
