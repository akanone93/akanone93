-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO settlement.batch_line (batch_id, account_id, account_seq, movement_id, relates_to,
    kind, reference, order_reference, shop_id, gross, fee, tax, net, commission, posted_at)
SELECT $1, $2, l.seq, l.movement, l.relates, l.kind, l.reference, l.order_reference, l.shop,
    l.gross, l.fee, l.tax, l.net, l.commission,
    to_timestamp(l.posted::double precision / 1000)
FROM jsonb_to_recordset($3::text::jsonb) AS l (seq bigint, movement text, relates text,
    kind text, reference text, order_reference text, shop text, gross bigint, fee bigint,
    tax bigint, net bigint, commission bigint, posted bigint)
