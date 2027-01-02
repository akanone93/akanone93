-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- `movement` knows the code, the link or the till that was paid only as the one word that the quote
-- named (MER-050). This module looks the shop up itself, and a word that is none of this merchant
-- loses no payment: the money is noted at its first shop and the case is told to `risk`.
CREATE FUNCTION merchants.placed(request jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    place text := request->>'place';
    shop text;
    till text;
    code text;
BEGIN
    IF request ? 'shopId' THEN
        RETURN request;
    END IF;
    SELECT s.id, t.id, c.id INTO shop, till, code FROM merchants.code AS c
        JOIN merchants.till AS t ON t.row_id = c.till_row
        JOIN merchants.shop AS s ON s.row_id = t.shop_row
        JOIN merchants.merchant AS m ON m.row_id = s.merchant_row
        WHERE c.id = place AND m.id = request->>'merchantId';
    IF NOT FOUND THEN
        SELECT s.id, l.id INTO shop, code FROM merchants.link AS l
            JOIN merchants.shop AS s ON s.row_id = l.shop_row
            JOIN merchants.merchant AS m ON m.row_id = s.merchant_row
            WHERE l.id = place AND m.id = request->>'merchantId';
    END IF;
    IF NOT FOUND THEN
        SELECT s.id, t.id INTO shop, till FROM merchants.till AS t
            JOIN merchants.shop AS s ON s.row_id = t.shop_row
            JOIN merchants.merchant AS m ON m.row_id = s.merchant_row
            WHERE t.id = place AND m.id = request->>'merchantId';
    END IF;
    IF NOT FOUND THEN
        SELECT s.id INTO shop FROM merchants.shop AS s
            JOIN merchants.merchant AS m ON m.row_id = s.merchant_row
            WHERE m.id = request->>'merchantId' ORDER BY s.row_id LIMIT 1;
        request := request || '{"elsewhere": true}';
    END IF;
    RETURN request || jsonb_strip_nulls(jsonb_build_object('shopId', shop, 'tillId', till,
        'codeId', code));
END $$;
REVOKE EXECUTE ON FUNCTION merchants.placed(jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION merchants.placed(jsonb) TO merchants_write;

CREATE OR REPLACE FUNCTION merchants.note_payment(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    at timestamptz := (who->>'at')::timestamptz;
    m merchants.merchant;
    s merchants.shop;
    t merchants.till;
    c merchants.code;
    l merchants.link;
    p merchants.payment;
    seller text;
    news text := request->>'state';
    once boolean;
    ready boolean;
    other boolean := false;
BEGIN
    request := merchants.placed(request);
    SELECT * INTO m FROM merchants.merchant AS x WHERE x.id = request->>'merchantId'
        FOR NO KEY UPDATE;
    SELECT * INTO s FROM merchants.shop AS x WHERE x.id = request->>'shopId'
        AND x.merchant_row = m.row_id;
    SELECT * INTO t FROM merchants.till AS x WHERE x.id = request->>'tillId'
        AND x.shop_row = s.row_id;
    SELECT * INTO c FROM merchants.code AS x WHERE x.id = request->>'codeId'
        AND x.till_row = t.row_id FOR UPDATE;
    SELECT * INTO l FROM merchants.link AS x WHERE x.id = request->>'codeId'
        AND x.shop_row = s.row_id FOR UPDATE;
    IF s.row_id IS NULL OR (request ? 'tillId' AND t.row_id IS NULL)
        OR (request->>'amount' IS NULL) OR request->>'currency' <> m.currency THEN
        PERFORM merchants.refuse('MNONE');
    END IF;
    -- Whoever pays names the place. Another amount than the code or the link asks for is money for
    -- the shop, and never pays that code or link.
    IF request->>'amount' IS NOT NULL AND ((request->>'amount')::bigint
            - COALESCE((request->>'tip')::bigint, 0)) NOT BETWEEN
            COALESCE(c.amount, l.amount, l.min_amount, 0)
            AND COALESCE(c.amount, l.amount, l.max_amount, 9223372036854775807) THEN
        other := true;
        c := NULL;
        l := NULL;
    END IF;
    other := other OR COALESCE((request->>'elsewhere')::boolean, false);
    SELECT * INTO p FROM merchants.payment AS x WHERE x.movement_id = request->>'movementId'
        OR (request ? 'paymentId' AND x.id = (request->>'paymentId')::uuid);
    once := COALESCE(c.kind = 'dynamic', false) OR COALESCE(l.uses = 1, false);
    IF p.row_id IS NULL THEN
        -- Asked before money is taken: the code still has room. After it, the money is noted in
        -- any case, and a second payment of one code is reported.
        ready := NOT other AND m.state IN ('active', 'restricted') AND COALESCE(l.environment, 'live') = 'live'
            AND COALESCE(c.state, l.state, 'open') = 'open'
            AND (NOT once OR NOT EXISTS (SELECT FROM merchants.payment AS x
                WHERE (x.code_row = c.row_id OR x.link_row = l.row_id) AND x.state <> 'not_paid'))
            AND (l.row_id IS NULL OR l.used_count + (SELECT count(*) FROM merchants.payment AS x
                WHERE x.link_row = l.row_id AND x.state = 'not_yet_received') < l.uses)
            AND COALESCE(c.expires_at, l.expires_at, 'infinity') > at;
        IF news = 'asking' AND NOT ready THEN
            PERFORM merchants.refuse(CASE WHEN m.state IN ('active', 'restricted')
                THEN 'M2106' ELSE 'M2105' END);
        END IF;
        SELECT CASE WHEN c.created_by IS NOT NULL THEN c.created_by ELSE request->>'seller' END
            INTO seller;
        INSERT INTO merchants.payment (movement_id, reference, merchant_row, shop_row, till_row,
            shift_row, code_row, link_row, method, single, amount, tip, payer, order_reference,
            card_key, state, started_at)
        VALUES (request->>'movementId', request->>'reference', m.row_id, s.row_id, t.row_id,
            (SELECT h.row_id FROM merchants.shift AS h WHERE h.till_row = t.row_id
                AND h.closed_at IS NULL AND (seller IS NULL OR h.party_id = seller)
                ORDER BY h.row_id DESC LIMIT 1), c.row_id, l.row_id,
            COALESCE(request->>'method', 'qr_' || c.kind, CASE l.kind WHEN 'online' THEN 'online'
                WHEN 'manual' THEN 'link' WHEN 'invoice' THEN 'link' END, 'till_number'),
            once AND ready, (request->>'amount')::bigint, COALESCE((request->>'tip')::bigint, 0),
            CASE WHEN request ? 'payer' THEN sha256(convert_to(m.id || (request->>'payer'), 'UTF8'))
                END, l.order_reference, (request->>'cardKey')::uuid, 'not_yet_received',
            COALESCE((request->>'startedAt')::timestamptz, at))
        RETURNING * INTO p;
        IF NOT ready AND news = 'completed' THEN
            PERFORM merchants.send(m, 'risk_case', p.id::text, jsonb_build_object('merchantId',
                m.id, 'reason', CASE WHEN other THEN 'paid_otherwise' ELSE 'paid_after_end' END), at);
        END IF;
    ELSIF p.merchant_row <> m.row_id OR p.shop_row <> s.row_id THEN
        PERFORM merchants.refuse('MNONE');
    END IF;
    IF p.state = 'not_yet_received' AND news = 'completed' THEN
        UPDATE merchants.payment AS x SET state = 'received', final_at = at,
            movement_id = COALESCE(x.movement_id, request->>'movementId'),
            reference = COALESCE(request->>'reference', x.reference),
            amount = (request->>'amount')::bigint, tip = COALESCE((request->>'tip')::bigint, 0),
            fee = (request->>'fee')::bigint, tax = (request->>'tax')::bigint,
            receipt_code = given->>'receipt' WHERE x.row_id = p.row_id RETURNING * INTO p;
        UPDATE merchants.merchant AS x SET first_payment_at = at
            WHERE x.row_id = m.row_id AND x.first_payment_at IS NULL;
        UPDATE merchants.code AS x SET state = 'paid'
            WHERE x.row_id = c.row_id AND x.kind = 'dynamic' AND x.state = 'open';
        UPDATE merchants.link AS x SET used_count = x.used_count + 1,
            paid_total = x.paid_total + p.amount,
            state = CASE WHEN x.used_count + 1 = x.uses THEN 'paid' ELSE 'open' END
            WHERE x.row_id = l.row_id AND x.state = 'open';
        PERFORM merchants.send(m, 'tell', 'paid/' || p.id, jsonb_build_object('merchantId', m.id,
            'tillId', t.id, 'kind', 'paid', 'paymentId', p.id), at);
        RETURN QUERY SELECT jsonb_build_object('payment', merchants.payment_json(p)),
            jsonb_build_array(jsonb_build_object('type', 'paymentReceived', 'data',
                jsonb_strip_nulls(jsonb_build_object('merchantId', m.id, 'shopId', s.id,
                    'tillId', t.id, 'movementId', p.movement_id,
                    'amount', merchants.money(m.currency, p.amount), 'method', p.method))));
        RETURN;
    ELSIF p.state = 'not_yet_received' AND news = 'not_paid' THEN
        UPDATE merchants.payment AS x SET state = 'not_paid', final_at = at
            WHERE x.row_id = p.row_id RETURNING * INTO p;
    END IF;
    RETURN QUERY SELECT jsonb_build_object('payment', merchants.payment_json(p)), '[]'::jsonb;
END $$;
