-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT (settlement.batch_json(b) || jsonb_build_object('lines', (SELECT coalesce(jsonb_agg(
    jsonb_strip_nulls(jsonb_build_object('postedAt', settlement.instant(l.posted_at),
        'kind', l.kind, 'reference', l.reference, 'orderReference', l.order_reference,
        'gross', settlement.money(b.currency, l.gross), 'fee', settlement.money(b.currency, l.fee),
        'tax', settlement.money(b.currency, l.tax), 'net', settlement.money(b.currency, l.net)))
    ORDER BY l.account_seq), '[]') FROM settlement.batch_line l WHERE l.batch_id = b.id)))::text
FROM settlement.batch b WHERE b.id = $1 AND b.state <> 'open' AND b.line_count <= $2
LIMIT 1
