-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Sales that begin at the till, every reading operation, the work that is due, and the rights of
-- the roles.

-- A sale that the till starts with the code of a customer or with a card: noted before anything is
-- sent, so that a lost answer is asked for and never sent twice (MER-036, MER-037, MER-043).
CREATE FUNCTION merchants.start_sale(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    x record := merchants.seller(who, request);
    m merchants.merchant := x.m;
    t merchants.till := x.t;
    p merchants.payment;
    sum bigint := merchants.minor(m.currency, request->'amount');
BEGIN
    IF sum <= 0 THEN PERFORM merchants.refuse('MF001'); END IF;
    -- The same request again, after a try that ended half way or beside one that runs.
    PERFORM FROM merchants.till AS y WHERE y.row_id = t.row_id FOR NO KEY UPDATE;
    SELECT * INTO p FROM merchants.payment AS y WHERE y.card_key = merchants.named(given->>'reference');
    IF p.row_id IS NOT NULL THEN
        IF p.till_row <> t.row_id OR p.amount <> sum THEN PERFORM merchants.refuse('MREUS'); END IF;
        RETURN QUERY SELECT jsonb_build_object('payment', merchants.payment_json(p)), '[]'::jsonb;
        RETURN;
    END IF;
    INSERT INTO merchants.payment (id, merchant_row, shop_row, till_row, shift_row, method, amount, tip,
        card_key, card_asked_at, state, started_at)
    VALUES (merchants.named(given->>'reference'), m.row_id, t.shop_row, t.row_id, x.shift,
        given->>'method', sum,
        COALESCE(merchants.minor(m.currency, request->'tip'), 0), merchants.named(given->>'reference'),
        (who->>'at')::timestamptz, 'not_yet_received', (who->>'at')::timestamptz)
    RETURNING * INTO p;
    RETURN QUERY SELECT jsonb_build_object('payment', merchants.payment_json(p)), '[]'::jsonb;
END $$;

-- What became of the start of a sale. The processor knows the payment by one name; a refusal ends
-- the sale (MER-037).
CREATE FUNCTION merchants.name_card(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    p merchants.payment;
    at timestamptz := (who->>'at')::timestamptz;
    ended boolean := COALESCE((request->>'refused')::boolean, false);
BEGIN
    UPDATE merchants.payment AS x SET card_ref = COALESCE(x.card_ref, request->>'cardRef'),
        card_asked_at = at, state = CASE WHEN ended THEN 'not_paid' ELSE x.state END,
        final_at = CASE WHEN ended THEN at END
    WHERE x.card_key = (request->>'key')::uuid AND x.state = 'not_yet_received';
    SELECT * INTO p FROM merchants.payment AS x WHERE x.card_key = (request->>'key')::uuid;
    RETURN QUERY SELECT jsonb_build_object('payment', merchants.payment_json(p)), '[]'::jsonb;
END $$;

CREATE FUNCTION merchants.reader(who jsonb, request jsonb) RETURNS merchants.merchant
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant;
BEGIN
    SELECT * INTO m FROM merchants.merchant AS x WHERE x.id = request->>'merchantId';
    IF m.row_id IS NULL OR (NOT who ? 'staff' AND NOT EXISTS (
        SELECT FROM merchants.person_access AS a WHERE a.merchant_row = m.row_id
            AND a.party_id = who->>'person' AND a.active)) THEN
        PERFORM merchants.refuse('MNONE');
    ELSIF NOT who ? 'staff' AND (merchants.seat(who, m.row_id, NULL)).row_id IS NULL THEN
        PERFORM merchants.refuse('MDENY');
    END IF;
    RETURN m;
END $$;
-- Whether the person sees what belongs to this shop.
CREATE FUNCTION merchants.sees_shop(who jsonb, merchant bigint, shop bigint) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT who ? 'staff' OR (merchants.seat(who, merchant, shop)).row_id IS NOT NULL
$$;
CREATE FUNCTION merchants.sees_report(who jsonb, p merchants.payment) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT who ? 'staff' OR COALESCE((SELECT a.role <> 'cashier' OR EXISTS (
            SELECT FROM merchants.shift AS h WHERE h.row_id = p.shift_row
                AND h.party_id = a.party_id)
        FROM merchants.seat(who, p.merchant_row, p.shop_row) AS a WHERE a.row_id IS NOT NULL), false)
$$;
CREATE FUNCTION merchants.report_row(key text, number bigint, gross numeric, tips numeric,
    fees numeric, taxes numeric, refunds numeric, currency text) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('key', key, 'payments', number,
        'gross', merchants.money(currency, gross), 'tips', merchants.money(currency, tips),
        'fees', merchants.money(currency, fees), 'taxes', merchants.money(currency, taxes),
        'net', merchants.money(currency, gross + tips - fees - taxes),
        'refunds', merchants.money(currency, refunds), 'cashEntered', merchants.money(currency,
            COALESCE((SELECT h.cash_entered FROM merchants.shift AS h
                WHERE key ~ '^[0-9a-f-]{36}$' AND h.id::text = key), 0)))
$$;

CREATE FUNCTION merchants.get_merchant(who jsonb, request jsonb, given jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.reader(who, request);
    whole boolean := who ? 'staff' OR (merchants.seat(who || '{"rights": ["owner"]}', m.row_id,
        NULL)).role = 'owner';
    manages jsonb := who || '{"rights": ["manage"]}';
BEGIN
    RETURN jsonb_build_object('merchant', merchants.record_json(m) - CASE WHEN whole
            THEN '{}'::text[] ELSE '{walletId,contractRef,applicationId,feePlan}'::text[] END,
        'shops', (SELECT COALESCE(jsonb_agg(merchants.shop_json(s) ORDER BY s.row_id), '[]')
            FROM merchants.shop AS s WHERE s.merchant_row = m.row_id
                AND merchants.sees_shop(who, m.row_id, s.row_id)),
        'tills', (SELECT COALESCE(jsonb_agg(merchants.till_json(t) ORDER BY t.row_id), '[]')
            FROM merchants.shop AS s JOIN merchants.till AS t ON t.shop_row = s.row_id
            WHERE s.merchant_row = m.row_id AND merchants.sees_shop(who, m.row_id, s.row_id)),
        'persons', (SELECT COALESCE(jsonb_agg(merchants.access_json(a, s, m) ORDER BY a.row_id),
                '[]') FROM merchants.person_access AS a
                JOIN merchants.shop AS s ON s.row_id = a.shop_row
            WHERE a.merchant_row = m.row_id AND a.active AND (a.party_id = who->>'person'
                OR merchants.sees_shop(manages, m.row_id, s.row_id))));
END $$;

CREATE FUNCTION merchants.list_merchants(who jsonb, request jsonb, given jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    WITH found AS (SELECT m AS row, m.row_id FROM merchants.merchant AS m
        WHERE m.row_id > COALESCE((request->>'pageToken')::bigint, 0)
            AND (NOT request ? 'state' OR m.state = merchants.plain('STATE', request->>'state'))
            AND (NOT request ? 'category' OR m.category = request->>'category')
            AND (NOT request ? 'language' OR m.language = request->>'language')
            AND (NOT request ? 'reasonCode' OR m.reason_code = request->>'reasonCode')
        ORDER BY m.row_id LIMIT (given->>'page')::integer + 1),
    page AS (SELECT * FROM found ORDER BY row_id LIMIT (given->>'page')::integer)
    SELECT jsonb_strip_nulls(jsonb_build_object('merchants', (SELECT COALESCE(jsonb_agg(
            merchants.record_json(p.row) ORDER BY p.row_id), '[]') FROM page AS p),
        'nextPageToken', (SELECT max(p.row_id)::text FROM page AS p
            WHERE (SELECT count(*) FROM found) > (given->>'page')::integer)))
$$;

CREATE FUNCTION merchants.list_links(who jsonb, request jsonb, given jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.reader(who, request);
BEGIN
    RETURN (WITH found AS (SELECT l AS row, l.row_id FROM merchants.link AS l
            JOIN merchants.shop AS s ON s.row_id = l.shop_row
        WHERE s.merchant_row = m.row_id AND (NOT request ? 'shopId' OR s.id = request->>'shopId')
            AND l.environment = 'live' AND merchants.sees_shop(who, m.row_id, s.row_id)
            AND l.row_id < COALESCE((request->>'pageToken')::bigint, 9223372036854775807)
            AND (NOT request ? 'state'
                OR l.state = merchants.plain('CODE_STATE', request->>'state'))
        ORDER BY l.row_id DESC LIMIT (given->>'page')::integer + 1),
    page AS (SELECT * FROM found ORDER BY row_id DESC LIMIT (given->>'page')::integer)
    SELECT jsonb_strip_nulls(jsonb_build_object('links', (SELECT COALESCE(jsonb_agg(
            merchants.link_json(p.row) ORDER BY p.row_id DESC), '[]') FROM page AS p),
        'nextPageToken', (SELECT min(p.row_id)::text FROM page AS p
            WHERE (SELECT count(*) FROM found) > (given->>'page')::integer))));
END $$;

CREATE FUNCTION merchants.list_payments(who jsonb, request jsonb, given jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.reader(who, request);
    page_size integer := least(CASE WHEN COALESCE((request->>'pageSize')::integer, 0) > 0
        THEN (request->>'pageSize')::integer ELSE (given->>'page')::integer END,
        (given->>'page')::integer);
    shop bigint := (SELECT s.row_id FROM merchants.shop AS s WHERE s.id = request->>'shopId');
    till bigint := (SELECT t.row_id FROM merchants.till AS t WHERE t.id = request->>'tillId');
    turn bigint := (SELECT h.row_id FROM merchants.shift AS h
        WHERE h.id = (request->>'shiftId')::uuid);
BEGIN
    RETURN (WITH found AS (SELECT p AS row, p.row_id FROM merchants.payment AS p
        WHERE p.merchant_row = m.row_id AND p.environment = 'live'
            AND p.row_id < COALESCE((request->>'pageToken')::bigint, 9223372036854775807)
            AND (NOT request ? 'shopId' OR p.shop_row = shop)
            AND (NOT request ? 'tillId' OR p.till_row = till)
            AND (NOT request ? 'shiftId' OR p.shift_row = turn)
            AND (NOT request ? 'from' OR p.started_at >= (request->>'from')::timestamptz)
            AND (NOT request ? 'to' OR p.started_at < (request->>'to')::timestamptz)
            AND (NOT request ? 'state'
                OR p.state = merchants.plain('SHOWN_STATE', request->>'state'))
            AND merchants.sees(who, p)
        ORDER BY p.row_id DESC LIMIT page_size + 1),
    page AS (SELECT * FROM found ORDER BY row_id DESC LIMIT page_size)
    SELECT jsonb_strip_nulls(jsonb_build_object('payments', (SELECT COALESCE(jsonb_agg(
            merchants.payment_json(p.row) ORDER BY p.row_id DESC), '[]') FROM page AS p),
        'nextPageToken', (SELECT min(p.row_id)::text FROM page AS p
            WHERE (SELECT count(*) FROM found) > page_size), 'asOf', who->>'at')));
END $$;

CREATE FUNCTION merchants.get_payment(who jsonb, request jsonb, given jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.reader(who, request);
BEGIN
    IF (request ? 'paymentId') = (request ? 'reference') THEN PERFORM merchants.refuse('MF012');
    END IF;
    RETURN jsonb_build_object('payment', merchants.payment_json(merchants.payment_of(who,
        m.row_id, request)));
END $$;
-- Every person of the merchant with the right may check a receipt, also one of another shift. A
-- wrong code and the code of another merchant are answered alike (MER-053).
CREATE FUNCTION merchants.check_receipt(who jsonb, request jsonb, given jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.reader(who, request);
    p merchants.payment;
BEGIN
    SELECT * INTO p FROM merchants.payment AS x WHERE x.merchant_row = m.row_id
        AND x.receipt_code = request->>'receiptCode' AND x.environment = 'live';
    IF p.row_id IS NULL THEN PERFORM merchants.refuse('MNONE'); END IF;
    RETURN jsonb_build_object('amount', merchants.money(m.currency, p.amount + p.tip),
        'paidAt', merchants.moment(p.final_at), 'state', merchants.word('SHOWN_STATE', p.state));
END $$;

CREATE FUNCTION merchants.get_price_list(who jsonb, request jsonb, given jsonb) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT merchants.price_json(merchants.reader(who, request))
$$;

CREATE FUNCTION merchants.list_disputes(who jsonb, request jsonb, given jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant;
BEGIN
    IF request ? 'merchantId' THEN m := merchants.reader(who, request);
    ELSIF NOT who ? 'staff' THEN PERFORM merchants.refuse('MF018'); END IF;
    RETURN (WITH found AS (SELECT d AS row, d.row_id FROM merchants.dispute_notice AS d
            JOIN merchants.payment AS p ON p.row_id = d.payment_row
        WHERE (m.row_id IS NULL OR d.merchant_row = m.row_id)
            AND d.row_id < COALESCE((request->>'pageToken')::bigint, 9223372036854775807)
            AND (NOT request ? 'state'
                OR d.state = merchants.plain('NOTICE_STATE', request->>'state'))
            AND merchants.sees_shop(who, d.merchant_row, p.shop_row)
        ORDER BY d.row_id DESC LIMIT (given->>'page')::integer + 1),
    page AS (SELECT * FROM found ORDER BY row_id DESC LIMIT (given->>'page')::integer)
    SELECT jsonb_strip_nulls(jsonb_build_object('disputes', (SELECT COALESCE(jsonb_agg(
            merchants.dispute_json(p.row) ORDER BY p.row_id DESC), '[]') FROM page AS p),
        'nextPageToken', (SELECT min(p.row_id)::text FROM page AS p
            WHERE (SELECT count(*) FROM found) > (given->>'page')::integer))));
END $$;

CREATE FUNCTION merchants.list_keys(who jsonb, request jsonb, given jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.reader(who, request);
BEGIN
    RETURN (SELECT jsonb_build_object('keys', COALESCE(jsonb_agg(x.key ORDER BY x.row_id DESC),
            '[]')) FROM (SELECT k.row_id, merchants.key_json(k, (who->>'at')::timestamptz) AS key
        FROM merchants.api_key AS k JOIN merchants.shop AS s ON s.row_id = k.shop_row
        WHERE s.merchant_row = m.row_id AND (NOT request ? 'shopId' OR s.id = request->>'shopId')
            AND merchants.sees_shop(who, m.row_id, s.row_id)
        ORDER BY k.row_id DESC LIMIT 1000) AS x);
END $$;
CREATE FUNCTION merchants.list_webhooks(who jsonb, request jsonb, given jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.reader(who, request);
BEGIN
    RETURN (SELECT jsonb_build_object('webhooks', COALESCE(jsonb_agg(x.hook ORDER BY x.row_id),
            '[]')) FROM (SELECT w.row_id, merchants.webhook_json(w) AS hook
        FROM merchants.webhook AS w JOIN merchants.shop AS s ON s.row_id = w.shop_row
        WHERE s.merchant_row = m.row_id AND (NOT request ? 'shopId' OR s.id = request->>'shopId')
            AND merchants.sees_shop(who, m.row_id, s.row_id)
        ORDER BY w.row_id LIMIT 1000) AS x);
END $$;
-- The poster of a till: only for its code in force (MER-044).
CREATE FUNCTION merchants.poster(who jsonb, request jsonb, given jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.reader(who, request);
    t merchants.till := merchants.till_of(m.id, request->>'tillId');
    c merchants.code;
BEGIN
    IF NOT merchants.sees_shop(who, m.row_id, t.shop_row) THEN PERFORM merchants.refuse('MDENY');
    END IF;
    PERFORM merchants.must(m, 'keep');
    SELECT * INTO c FROM merchants.code AS x WHERE x.till_row = t.row_id AND x.kind = 'static'
        AND x.state = 'open';
    IF c.row_id IS NULL THEN PERFORM merchants.refuse('M2106'); END IF;
    RETURN jsonb_build_object('code', merchants.code_json(c));
END $$;

-- What a code shows of its merchant, for the module to write its content.
CREATE FUNCTION merchants.picture(code text) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('name', m.public_name, 'category', m.category,
        'number', t.number, 'currency', m.currency, 'shop', s.id))
    FROM merchants.code AS c JOIN merchants.till AS t ON t.row_id = c.till_row
        JOIN merchants.shop AS s ON s.row_id = t.shop_row
        JOIN merchants.merchant AS m ON m.row_id = s.merchant_row WHERE c.id = code
$$;
-- What the module needs to know of a merchant before it asks others.
CREATE FUNCTION merchants.facts(merchant text) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('merchantId', m.id, 'partyId', m.party_id,
        'state', m.state, 'walletId', m.wallet_id, 'currency', m.currency, 'timing', m.timing,
        'applicationId', m.application_id, 'items', merchants.open_items(m.row_id),
        'seen', COALESCE((SELECT max(p.row_id) FROM merchants.payment AS p
            WHERE p.merchant_row = m.row_id), 0)))
    FROM merchants.merchant AS m WHERE m.id = merchant OR m.row_id = (
        SELECT s.merchant_row FROM merchants.shop AS s WHERE s.id = merchant)
$$;
CREATE FUNCTION merchants.merchant_of_party(party text) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT m.id FROM merchants.merchant AS m WHERE m.party_id = party AND m.state <> 'closed'
$$;

-- What keeps a person or a company from leaving (MER-087): an own merchant, or work in a shop, which
-- the closing itself ends.
CREATE FUNCTION merchants.ties(party text) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT COALESCE(jsonb_agg(t.tie), '[]') FROM (
        SELECT jsonb_build_object('id', m.id, 'own', true) AS tie FROM merchants.merchant AS m
            WHERE m.party_id = party AND m.state <> 'closed'
        UNION SELECT jsonb_build_object('id', m.id, 'own', true)
            FROM merchants.person_access AS a JOIN merchants.merchant AS m
                ON m.row_id = a.merchant_row
            WHERE a.party_id = party AND a.active AND a.role = 'owner' AND m.state <> 'closed'
        UNION SELECT jsonb_build_object('id', s.id, 'own', false)
            FROM merchants.person_access AS a JOIN merchants.shop AS s ON s.row_id = a.shop_row
            WHERE a.party_id = party AND a.active) AS t
$$;

-- What is due, a page at a time: `errands`, `deliveries`, `cards`, `wallets`, `refunds`.
CREATE FUNCTION merchants.due(what text, at timestamptz, page integer) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE what
    WHEN 'errands' THEN (SELECT jsonb_agg(jsonb_build_object('row', e.row_id::text,
            'task', e.task, 'name', e.name, 'what', e.what, 'held', EXISTS (
                SELECT FROM merchants.person_access AS a JOIN merchants.shop AS s
                    ON s.row_id = a.shop_row WHERE a.active AND a.party_id = e.what->>'partyId'
                    AND s.id = e.what->>'shopId'))) FROM (
        SELECT * FROM merchants.errand AS x WHERE x.done_at IS NULL AND x.next_at <= at
        ORDER BY x.next_at, x.row_id LIMIT page) AS e)
    WHEN 'deliveries' THEN (SELECT jsonb_agg(jsonb_build_object('id', d.id,
            'attempts', d.attempts, 'content', d.content, 'address', w.address, 'webhook', w.id))
        FROM (SELECT * FROM merchants.webhook_delivery AS x WHERE x.state = 'pending'
            AND x.next_at <= at ORDER BY x.next_at, x.row_id LIMIT page) AS d
        JOIN merchants.webhook AS w ON w.row_id = d.webhook_row)
    WHEN 'cards' THEN (SELECT jsonb_agg(jsonb_build_object('key', p.card_key,
            'paymentId', p.id, 'method', p.method, 'amount', p.amount + p.tip)) FROM (
        SELECT * FROM merchants.payment AS x WHERE x.state = 'not_yet_received'
            AND x.card_key IS NOT NULL AND x.card_asked_at <= at
        ORDER BY x.card_asked_at, x.row_id LIMIT page) AS p)
    WHEN 'wallets' THEN (SELECT jsonb_agg(jsonb_build_object('merchantId', m.id)) FROM (
        SELECT * FROM merchants.merchant AS x WHERE x.state = 'approved'
        ORDER BY x.row_id LIMIT page) AS m)
    WHEN 'refunds' THEN (SELECT jsonb_agg(jsonb_build_object('refundId', r.id)) FROM (
        SELECT * FROM merchants.refund AS x WHERE x.state = 'open' AND x.ends_at = 'infinity'
            AND x.movement_id IS NULL ORDER BY x.row_id LIMIT page) AS r) END
$$;
CREATE FUNCTION merchants.errand_done(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE merchants.errand AS e SET attempts = e.attempts + 1,
        done_at = CASE WHEN (request->>'good')::boolean THEN (who->>'at')::timestamptz END,
        next_at = (who->>'at')::timestamptz
            + make_interval(secs => least(60 * power(2, least(e.attempts, 10)), 3600))
    WHERE e.row_id = (request->>'row')::bigint AND e.done_at IS NULL;
    SELECT '{}'::jsonb, '[]'::jsonb
$$;
CREATE FUNCTION merchants.forget(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    DELETE FROM merchants.signed_call AS c WHERE (c.key_row, c.nonce) IN (
        SELECT x.key_row, x.nonce FROM merchants.signed_call AS x
        WHERE x.at < (who->>'at')::timestamptz - interval '15 minutes'
        ORDER BY x.at LIMIT (given->>'page')::integer);
    SELECT '{}'::jsonb, '[]'::jsonb
$$;

-- Growth without a history, money given back without sales, and payments of related persons
-- (MER-083). The figures of a day against the days before it.
CREATE FUNCTION merchants.watch_risk(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    at timestamptz := (who->>'at')::timestamptz;
    m merchants.merchant;
    today date := (at AT TIME ZONE 'UTC')::date;
    day_sum numeric;
    usual numeric;
    returned numeric;
    why text;
BEGIN
    SELECT * INTO m FROM merchants.merchant AS x WHERE x.id = request->>'merchantId' FOR SHARE;
    IF m.row_id IS NULL OR m.state NOT IN ('active', 'restricted') THEN RETURN; END IF;
    SELECT COALESCE(sum(d.paid) FILTER (WHERE d.day = today), 0),
        COALESCE(sum(d.paid) FILTER (WHERE d.day < today), 0) / 28,
        COALESCE(sum(d.refunded) FILTER (WHERE d.day = today), 0)
        INTO day_sum, usual, returned FROM merchants.day_total AS d
        WHERE d.merchant_row = m.row_id AND d.day BETWEEN today - 28 AND today;
    FOREACH why IN ARRAY ARRAY[
        CASE WHEN day_sum > (given->>'growthFloor')::bigint
            AND day_sum > usual * (given->>'growthTimes')::integer THEN 'growth' END,
        CASE WHEN returned > (given->>'refundFloor')::bigint
            AND returned * 1000000 > day_sum * (given->>'refundShare')::bigint THEN 'refunds' END,
        CASE WHEN (request->>'related')::boolean THEN 'related' END] LOOP
        IF why IS NOT NULL THEN
            PERFORM merchants.send(m, 'risk_case', m.id || '/' || why || '/'
                || to_char(at AT TIME ZONE 'UTC', 'YYYY-MM-DD'), jsonb_build_object('merchantId',
                m.id, 'reason', why), at);
        END IF;
    END LOOP;
    RETURN QUERY SELECT '{}'::jsonb, '[]'::jsonb;
END $$;

-- A key is taken for one request; the first answer is given again (as in every module).
CREATE FUNCTION merchants.take_key(caller_of text, operation_of text, key_of uuid, content_of text,
    OUT outcome text, OUT first_answer text)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found_content bytea;
BEGIN
    PERFORM pg_advisory_xact_lock(hashtextextended(caller_of || '/' || operation_of || '/'
        || key_of::text, 2100));
    SELECT r.content, r.answer INTO found_content, first_answer FROM merchants.request AS r
        WHERE r.caller = caller_of AND r.operation = operation_of AND r.key = key_of;
    outcome := CASE WHEN found_content IS NULL THEN 'NEW'
        WHEN found_content = sha256(convert_to(content_of, 'UTF8')) THEN 'SAME'
        ELSE 'KEY_REUSED' END;
    IF outcome <> 'SAME' THEN first_answer := NULL; END IF;
END $$;

-- The one door of every change and of every reading: only names of this list are called.
CREATE FUNCTION merchants.change(name text, who jsonb, request jsonb, given jsonb,
    OUT answer text, OUT events text)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    a jsonb;
    e jsonb;
BEGIN
    IF name <> ALL (ARRAY['apply', 'identified', 'activate', 'upgrade', 'accept_contract',
        'approve_contract', 'decide_application', 'approve_name', 'change_name', 'change_category',
        'add_shop', 'add_till', 'update_shop', 'update_till', 'give_access', 'remove_access',
        'person_left', 'open_shift', 'close_shift', 'create_code', 'create_link', 'cancel_link',
        'replace_code', 'note_payment', 'start_sale', 'name_card', 'expire', 'prepare_refund',
        'note_refund', 'end_refunds', 'put_price_list', 'open_dispute', 'answer_dispute',
        'expire_disputes', 'decide_dispute', 'set_status', 'close_merchant', 'create_key',
        'revoke_key', 'put_webhook', 'repeat_notices', 'delivered', 'take_call', 'create_online',
        'cancel_online', 'refund_online', 'errand_done', 'forget', 'watch_risk'])
    THEN
        RAISE EXCEPTION 'no such change' USING ERRCODE = 'WC003';
    END IF;
    EXECUTE format('SELECT x.answer, x.events FROM merchants.%I($1, $2, $3) AS x', name)
        INTO a, e USING who, request, given;
    answer := a::text;
    events := e::text;
END $$;
CREATE FUNCTION merchants.reading(name text, who jsonb, request jsonb, given jsonb) RETURNS text
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    a jsonb;
BEGIN
    IF name <> ALL (ARRAY['get_merchant', 'list_merchants', 'list_links', 'list_payments',
        'get_payment', 'check_receipt', 'get_price_list', 'list_disputes', 'list_keys',
        'list_webhooks', 'poster', 'report', 'get_online']) THEN
        RAISE EXCEPTION 'no such reading' USING ERRCODE = 'WC003';
    END IF;
    EXECUTE format('SELECT merchants.%I($1, $2, $3)', name) INTO a USING who, request, given;
    RETURN a::text;
END $$;

GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA merchants TO merchants_write;
DO $$
DECLARE
    f record;
BEGIN
    -- Whoever only reads calls only what cannot write.
    FOR f IN SELECT p.oid::regprocedure AS name FROM pg_proc AS p
        JOIN pg_namespace AS n ON n.oid = p.pronamespace
        WHERE n.nspname = 'merchants' AND p.provolatile <> 'v' LOOP
        EXECUTE format('GRANT EXECUTE ON FUNCTION %s TO merchants_read', f.name);
    END LOOP;
END $$;
