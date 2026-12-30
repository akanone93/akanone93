-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Shifts, codes, links and the payments that a merchant sees (MER-014, MER-030 to MER-054).

CREATE TABLE merchants.link (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id text NOT NULL UNIQUE CHECK (id ~ '^lnk_[0-9a-z]{26}$'),
    shop_row bigint NOT NULL REFERENCES merchants.shop,
    kind text NOT NULL CHECK (kind IN ('manual', 'invoice', 'online')),
    environment text NOT NULL DEFAULT 'live' CHECK (environment IN ('test', 'live')),
    uses integer NOT NULL CHECK (uses BETWEEN 1 AND 1000000),
    used_count integer NOT NULL DEFAULT 0 CHECK (used_count BETWEEN 0 AND uses),
    paid_total bigint NOT NULL DEFAULT 0 CHECK (paid_total >= 0),
    amount bigint CHECK (amount > 0),
    min_amount bigint CHECK (min_amount > 0),
    max_amount bigint CHECK (max_amount >= min_amount),
    expires_at timestamptz NOT NULL,
    order_reference text CHECK (order_reference ~ '^[ -~]{1,64}$'),
    invoice_ref text CHECK (invoice_ref ~ '^inv_[0-9a-z]{26}$'),
    description text CHECK (length(description) <= 140),
    return_address text CHECK (length(return_address) <= 500),
    language text NOT NULL,
    key_row bigint,
    created_at timestamptz NOT NULL,
    state text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'paid', 'expired', 'cancelled',
        'void')),
    CHECK (amount IS NULL OR (min_amount IS NULL AND max_amount IS NULL)),
    CHECK ((kind = 'invoice') = (invoice_ref IS NOT NULL)),
    CHECK (kind = 'manual' OR (uses = 1 AND amount IS NOT NULL)),
    CHECK ((kind = 'online') = (key_row IS NOT NULL)),
    CHECK (kind <> 'online' OR (order_reference IS NOT NULL AND return_address IS NOT NULL)),
    CHECK (state <> 'paid' OR used_count = uses)
);
CREATE UNIQUE INDEX link_order ON merchants.link (shop_row, environment, order_reference)
    WHERE kind = 'online';
CREATE UNIQUE INDEX link_invoice ON merchants.link (invoice_ref)
    WHERE invoice_ref IS NOT NULL AND state IN ('open', 'paid');
CREATE INDEX link_by_shop ON merchants.link (shop_row, row_id);
CREATE INDEX link_due ON merchants.link (expires_at, row_id) WHERE state = 'open';
-- The same request has the same name, here and at every other module.
CREATE FUNCTION merchants.named(reference text) RETURNS uuid
LANGUAGE sql IMMUTABLE STRICT SET search_path = pg_catalog, pg_temp AS $$
    SELECT encode(substr(sha256(convert_to(reference, 'UTF8')), 1, 16), 'hex')::uuid
$$;

CREATE FUNCTION merchants.guard_link() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state <> 'open' OR NEW.used_count < OLD.used_count OR NEW.paid_total < OLD.paid_total
        OR to_jsonb(NEW) - '{state,used_count,paid_total,cause_id}'::text[]
        <> to_jsonb(OLD) - '{state,used_count,paid_total,cause_id}'::text[] THEN
        RAISE EXCEPTION 'a link only counts and ends' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_link BEFORE UPDATE ON merchants.link
    FOR EACH ROW EXECUTE FUNCTION merchants.guard_link();
SELECT kit.keep('merchants.link', 'state');

CREATE TABLE merchants.payment (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    movement_id text UNIQUE CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    reference text,
    merchant_row bigint NOT NULL REFERENCES merchants.merchant,
    shop_row bigint NOT NULL REFERENCES merchants.shop,
    till_row bigint REFERENCES merchants.till,
    shift_row bigint REFERENCES merchants.shift,
    code_row bigint REFERENCES merchants.code,
    link_row bigint REFERENCES merchants.link,
    environment text NOT NULL DEFAULT 'live' CHECK (environment IN ('test', 'live')),
    method text NOT NULL CHECK (method IN ('qr_static', 'qr_dynamic', 'till_number', 'link',
        'online', 'scan_customer', 'card', 'network_qr')),
    -- The code or link can be paid once, and this payment has it.
    single boolean NOT NULL DEFAULT false,
    amount bigint NOT NULL CHECK (amount > 0),
    tip bigint NOT NULL DEFAULT 0 CHECK (tip >= 0),
    fee bigint NOT NULL DEFAULT 0 CHECK (fee >= 0),
    tax bigint NOT NULL DEFAULT 0 CHECK (tax >= 0),
    -- Payments of one payer to one merchant can be counted, and nobody can be found from it.
    payer bytea CHECK (length(payer) = 32),
    order_reference text,
    -- At the processor, for a card. The request key is made before anything is sent.
    card_key uuid UNIQUE,
    card_ref text UNIQUE,
    card_asked_at timestamptz,
    receipt_code text UNIQUE CHECK (receipt_code ~ '^[0-9A-Z]{10}$'),
    refunded bigint NOT NULL DEFAULT 0 CHECK (refunded >= 0),
    state text NOT NULL CHECK (state IN ('not_yet_received', 'received', 'not_paid',
        'refunded_part', 'refunded')),
    started_at timestamptz NOT NULL,
    final_at timestamptz,
    CHECK (refunded <= amount + tip),
    CHECK (state <> 'refunded' OR refunded = amount + tip),
    CHECK (state <> 'refunded_part' OR (refunded > 0 AND refunded < amount + tip)),
    CHECK (state IN ('refunded_part', 'refunded') OR refunded = 0),
    CHECK ((state = 'not_yet_received') = (final_at IS NULL)),
    -- Received money has its movement and its receipt.
    CHECK (state IN ('not_yet_received', 'not_paid') OR receipt_code IS NOT NULL),
    CHECK (state IN ('not_yet_received', 'not_paid') OR movement_id IS NOT NULL
        OR environment = 'test')
);
CREATE UNIQUE INDEX payment_single_code ON merchants.payment (code_row)
    WHERE single AND code_row IS NOT NULL AND state <> 'not_paid';
CREATE UNIQUE INDEX payment_single_link ON merchants.payment (link_row)
    WHERE single AND link_row IS NOT NULL AND state <> 'not_paid';
CREATE INDEX payment_by_code ON merchants.payment (code_row) WHERE code_row IS NOT NULL;
CREATE INDEX payment_by_link ON merchants.payment (link_row) WHERE link_row IS NOT NULL;
CREATE INDEX payment_by_merchant ON merchants.payment (merchant_row, row_id);
CREATE INDEX payment_by_shop ON merchants.payment (shop_row, row_id);
CREATE INDEX payment_by_shift ON merchants.payment (shift_row, row_id) WHERE shift_row IS NOT NULL;
CREATE INDEX payment_by_reference ON merchants.payment (merchant_row, reference);
CREATE INDEX payment_by_day ON merchants.payment (merchant_row, final_at);
CREATE INDEX payment_running ON merchants.payment (merchant_row) WHERE state = 'not_yet_received';
CREATE INDEX payment_card_open ON merchants.payment (card_asked_at, row_id)
    WHERE state = 'not_yet_received' AND card_key IS NOT NULL;

CREATE FUNCTION merchants.guard_payment() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.merchant_row <> OLD.merchant_row OR NEW.shop_row <> OLD.shop_row
        OR NEW.till_row IS DISTINCT FROM OLD.till_row OR NEW.code_row IS DISTINCT FROM OLD.code_row
        OR NEW.link_row IS DISTINCT FROM OLD.link_row OR NEW.method <> OLD.method
        OR NEW.environment <> OLD.environment OR NEW.refunded < OLD.refunded
        OR (OLD.movement_id IS NOT NULL AND NEW.movement_id IS DISTINCT FROM OLD.movement_id)
        OR (OLD.state <> 'not_yet_received' AND (NEW.amount <> OLD.amount OR NEW.tip <> OLD.tip
            OR NEW.fee <> OLD.fee OR NEW.tax <> OLD.tax
            OR NEW.receipt_code IS DISTINCT FROM OLD.receipt_code
            OR NEW.final_at IS DISTINCT FROM OLD.final_at))
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('not_yet_received', 'received'), ('not_yet_received', 'not_paid'),
            ('received', 'refunded_part'), ('received', 'refunded'),
            ('refunded_part', 'refunded'))) THEN
        RAISE EXCEPTION 'this change of a payment is not allowed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_payment BEFORE UPDATE ON merchants.payment
    FOR EACH ROW EXECUTE FUNCTION merchants.guard_payment();
SELECT kit.keep('merchants.payment', 'state');

CREATE FUNCTION merchants.payment_json(p merchants.payment) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', p.id, 'movementId', p.movement_id,
        'reference', p.reference, 'shopId', s.id,
        'tillId', (SELECT t.id FROM merchants.till AS t WHERE t.row_id = p.till_row),
        'shiftId', (SELECT h.id FROM merchants.shift AS h WHERE h.row_id = p.shift_row),
        'codeId', (SELECT c.id FROM merchants.code AS c WHERE c.row_id = p.code_row),
        'linkId', (SELECT l.id FROM merchants.link AS l WHERE l.row_id = p.link_row),
        'method', merchants.word('METHOD', p.method), 'amount', merchants.money(m.currency, p.amount),
        'tip', merchants.money(m.currency, p.tip), 'fee', merchants.money(m.currency, p.fee),
        'tax', merchants.money(m.currency, p.tax),
        'net', merchants.money(m.currency, p.amount + p.tip - p.fee - p.tax),
        'receiptCode', p.receipt_code, 'state', merchants.word('SHOWN_STATE', p.state),
        'refundedTotal', merchants.money(m.currency, p.refunded),
        'orderReference', p.order_reference, 'startedAt', merchants.moment(p.started_at),
        'finalAt', merchants.moment(p.final_at)))
    FROM merchants.merchant AS m JOIN merchants.shop AS s ON s.row_id = p.shop_row
    WHERE m.row_id = p.merchant_row
$$;

CREATE FUNCTION merchants.link_json(l merchants.link) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', l.id, 'shopId', s.id,
        'kind', merchants.word('LINK_KIND', l.kind), 'address', l.id, 'uses', l.uses,
        'usedCount', l.used_count, 'paidTotal', merchants.money(m.currency, l.paid_total),
        'amount', merchants.money(m.currency, l.amount),
        'minAmount', merchants.money(m.currency, l.min_amount),
        'maxAmount', merchants.money(m.currency, l.max_amount),
        'expiresAt', merchants.moment(l.expires_at), 'orderReference', l.order_reference,
        'invoiceRef', l.invoice_ref, 'description', l.description,
        'state', merchants.word('CODE_STATE', l.state)))
    FROM merchants.shop AS s JOIN merchants.merchant AS m ON m.row_id = s.merchant_row
    WHERE s.row_id = l.shop_row
$$;

-- What a shift has taken: the same on every repetition once it is closed (MER-073).
CREATE FUNCTION merchants.shift_json(h merchants.shift) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', h.id, 'tillId', t.id, 'partyId', h.party_id,
        'openedAt', merchants.moment(h.opened_at), 'closedAt', merchants.moment(h.closed_at),
        'counted', h.counted, 'cashEntered', merchants.money(m.currency, h.cash_entered),
        'totals', (SELECT jsonb_build_object('count', count(*),
            'qr', merchants.money(m.currency,
                COALESCE(sum(p.amount) FILTER (WHERE p.method <> 'card'), 0)),
            'card', merchants.money(m.currency,
                COALESCE(sum(p.amount) FILTER (WHERE p.method = 'card'), 0)),
            'refunds', merchants.money(m.currency, COALESCE(sum(p.refunded), 0)),
            'tips', merchants.money(m.currency, COALESCE(sum(p.tip), 0)))
            FROM merchants.payment AS p WHERE p.shift_row = h.row_id AND p.environment = 'live'
                AND p.state NOT IN ('not_yet_received', 'not_paid'))))
    FROM merchants.till AS t JOIN merchants.shop AS s ON s.row_id = t.shop_row
        JOIN merchants.merchant AS m ON m.row_id = s.merchant_row WHERE t.row_id = h.till_row
$$;

CREATE FUNCTION merchants.open_shift(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    t merchants.till := merchants.till_of(request->>'merchantId', request->>'tillId');
    m merchants.merchant := merchants.enter(who, request->>'merchantId', t.shop_row, false);
    h merchants.shift;
BEGIN
    PERFORM merchants.must(m, 'sell');
    IF NOT t.active OR NOT (SELECT s.active FROM merchants.shop AS s WHERE s.row_id = t.shop_row)
        THEN PERFORM merchants.refuse('M2105'); END IF;
    INSERT INTO merchants.shift (till_row, party_id, opened_at)
    VALUES (t.row_id, who->>'person', (who->>'at')::timestamptz)
    ON CONFLICT DO NOTHING RETURNING * INTO h;
    IF h.row_id IS NULL THEN PERFORM merchants.refuse('M2103'); END IF;
    RETURN QUERY SELECT jsonb_build_object('shift', merchants.shift_json(h)), '[]'::jsonb;
END $$;

CREATE FUNCTION merchants.close_shift(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.enter(who, request->>'merchantId', NULL, false);
    h merchants.shift;
BEGIN
    SELECT x.* INTO h FROM merchants.shift AS x JOIN merchants.till AS t ON t.row_id = x.till_row
        JOIN merchants.shop AS s ON s.row_id = t.shop_row
    WHERE x.id = (request->>'shiftId')::uuid AND s.merchant_row = m.row_id
        AND x.party_id = who->>'person' FOR UPDATE OF x;
    IF h.row_id IS NULL THEN PERFORM merchants.refuse('MNONE');
    ELSIF h.closed_at IS NOT NULL THEN PERFORM merchants.refuse('M2103'); END IF;
    UPDATE merchants.shift AS x SET closed_at = (who->>'at')::timestamptz, counted = true,
        cash_entered = merchants.minor(m.currency, request->'cashEntered')
    WHERE x.row_id = h.row_id RETURNING * INTO h;
    RETURN QUERY SELECT jsonb_build_object('shift', merchants.shift_json(h)), '[]'::jsonb;
END $$;

-- The till of a sale: the person may sell there, all is open, and where the shop has cashiers the
-- person has an open shift (MER-012, MER-014).
CREATE FUNCTION merchants.seller(who jsonb, request jsonb, OUT m merchants.merchant,
    OUT t merchants.till, OUT shift bigint)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    t := merchants.till_of(request->>'merchantId', request->>'tillId');
    m := merchants.enter(who, request->>'merchantId', t.shop_row, false);
    PERFORM merchants.must(m, 'sell');
    IF NOT t.active OR NOT (SELECT s.active FROM merchants.shop AS s WHERE s.row_id = t.shop_row)
        THEN PERFORM merchants.refuse('M2105'); END IF;
    SELECT h.row_id INTO shift FROM merchants.shift AS h
        WHERE h.till_row = t.row_id AND h.party_id = who->>'person' AND h.closed_at IS NULL
        FOR SHARE;
    IF shift IS NULL AND EXISTS (SELECT FROM merchants.person_access AS a
        WHERE a.shop_row = t.shop_row AND a.active AND 'sell' = ANY (a.rights)) THEN
        PERFORM merchants.refuse('M2103');
    END IF;
END $$;

CREATE FUNCTION merchants.create_code(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    x record := merchants.seller(who, request);
    c merchants.code;
    sum bigint := merchants.minor((x.m).currency, request->'amount');
BEGIN
    IF sum <= 0 THEN PERFORM merchants.refuse('MF001'); END IF;
    INSERT INTO merchants.code (id, till_row, kind, amount, reference, created_by, created_at,
        expires_at)
    VALUES (given->'ids'->>'code', (x.t).row_id, 'dynamic', sum, request->>'reference',
        who->>'person', (who->>'at')::timestamptz, (given->>'expiresAt')::timestamptz)
    RETURNING * INTO c;
    RETURN QUERY SELECT jsonb_build_object('code', merchants.code_json(c)), '[]'::jsonb;
END $$;

CREATE FUNCTION merchants.create_link(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    s merchants.shop := merchants.shop_of(request->>'merchantId', request->>'shopId');
    m merchants.merchant := merchants.enter(who, request->>'merchantId', s.row_id, false);
    l merchants.link;
    wished text := merchants.plain('LINK_KIND', request->>'kind');
BEGIN
    PERFORM merchants.must(m, 'grow');
    IF NOT s.active THEN PERFORM merchants.refuse('M2105'); END IF;
    IF wished = 'online' OR (wished = 'invoice') <> (request ? 'invoiceRef') THEN
        PERFORM merchants.refuse('MF010');
    END IF;
    BEGIN
        INSERT INTO merchants.link (id, shop_row, kind, uses, amount, min_amount,
            max_amount, expires_at, order_reference, invoice_ref, description, language, created_at)
        VALUES (given->'ids'->>'link', s.row_id, wished,
            (request->>'uses')::integer, merchants.minor(m.currency, request->'amount'),
            merchants.minor(m.currency, request->'minAmount'),
            merchants.minor(m.currency, request->'maxAmount'),
            (request->>'expiresAt')::timestamptz, request->>'orderReference',
            request->>'invoiceRef', request->>'description', s.language,
            (who->>'at')::timestamptz) RETURNING * INTO l;
    EXCEPTION WHEN unique_violation THEN
        PERFORM merchants.refuse('MF010');
    WHEN check_violation THEN
        PERFORM merchants.refuse('MF011');
    END;
    RETURN QUERY SELECT jsonb_build_object('link', merchants.link_json(l)), '[]'::jsonb;
END $$;

-- Nobody is paying it now (MER-042).
CREATE FUNCTION merchants.in_payment(code bigint, link bigint) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT FROM merchants.payment AS p WHERE p.code_row = code
            AND p.state = 'not_yet_received')
        OR EXISTS (SELECT FROM merchants.payment AS p WHERE p.link_row = link
            AND p.state = 'not_yet_received')
$$;

CREATE FUNCTION merchants.cancel_link(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant;
    l merchants.link;
    c merchants.code;
    shop bigint;
BEGIN
    IF (request ? 'linkId') = (request ? 'codeId') THEN PERFORM merchants.refuse('MF012'); END IF;
    SELECT COALESCE((SELECT x.shop_row FROM merchants.link AS x WHERE x.id = request->>'linkId'),
        (SELECT t.shop_row FROM merchants.code AS x JOIN merchants.till AS t
            ON t.row_id = x.till_row WHERE x.id = request->>'codeId')) INTO shop;
    m := merchants.enter(who, request->>'merchantId', shop, false);
    IF shop IS NULL OR NOT EXISTS (SELECT FROM merchants.shop AS s WHERE s.row_id = shop
        AND s.merchant_row = m.row_id) THEN PERFORM merchants.refuse('MNONE'); END IF;
    SELECT * INTO l FROM merchants.link AS x WHERE x.id = request->>'linkId' FOR UPDATE;
    SELECT * INTO c FROM merchants.code AS x WHERE x.id = request->>'codeId' FOR UPDATE;
    IF COALESCE(l.state, c.state) <> 'open' OR c.kind = 'static' OR l.kind = 'online'
        OR merchants.in_payment(c.row_id, l.row_id) THEN PERFORM merchants.refuse('M2106'); END IF;
    UPDATE merchants.link AS x SET state = 'cancelled' WHERE x.row_id = l.row_id;
    UPDATE merchants.code AS x SET state = 'cancelled' WHERE x.row_id = c.row_id;
    RETURN QUERY SELECT jsonb_build_object('state', 'MERCHANT_CODE_STATE_CANCELLED'), '[]'::jsonb;
END $$;

CREATE FUNCTION merchants.replace_code(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    t merchants.till := merchants.till_of(request->>'merchantId', request->>'tillId');
    m merchants.merchant := merchants.enter(who, request->>'merchantId', t.shop_row, true);
    c merchants.code;
BEGIN
    PERFORM merchants.must(m, 'keep');
    UPDATE merchants.code AS x SET state = 'void'
        WHERE x.till_row = t.row_id AND x.kind = 'static' AND x.state = 'open';
    INSERT INTO merchants.code (id, till_row, kind, created_at)
    VALUES (given->'ids'->>'code', t.row_id, 'static', (who->>'at')::timestamptz)
    RETURNING * INTO c;
    RETURN QUERY SELECT jsonb_build_object('code', merchants.code_json(c)), '[]'::jsonb;
END $$;

-- What was scanned or typed: `code`, `link` or `number` with its value. Refuses
-- everything that cannot be paid now, and says nothing about a person (MER-033, MER-034).
CREATE FUNCTION merchants.target(asked jsonb, at timestamptz) RETURNS jsonb
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant;
    s merchants.shop;
    t merchants.till;
    c merchants.code;
    l merchants.link;
    way text;
BEGIN
    IF asked ? 'number' THEN
        SELECT * INTO t FROM merchants.till AS x WHERE x.number = asked->>'number';
        SELECT * INTO c FROM merchants.code AS x WHERE x.till_row = t.row_id
            AND x.kind = 'static' AND x.state = 'open';
        way := 'till_number';
    ELSIF asked ? 'code' THEN
        SELECT * INTO c FROM merchants.code AS x WHERE x.id = asked->>'code';
        SELECT * INTO t FROM merchants.till AS x WHERE x.row_id = c.till_row;
        way := 'qr_' || c.kind;
    ELSE
        SELECT * INTO l FROM merchants.link AS x WHERE x.id = asked->>'link';
        way := CASE WHEN l.kind = 'online' THEN 'online' ELSE 'link' END;
    END IF;
    SELECT * INTO s FROM merchants.shop AS x WHERE x.row_id = COALESCE(t.shop_row, l.shop_row);
    SELECT * INTO m FROM merchants.merchant AS x WHERE x.row_id = s.merchant_row;
    -- A link of the test shop never takes real money (MER-099).
    IF m.row_id IS NULL OR (c.row_id IS NULL AND l.row_id IS NULL) OR l.environment = 'test' THEN
        PERFORM merchants.refuse('M2106');
    ELSIF m.state NOT IN ('active', 'restricted') OR NOT s.active OR NOT COALESCE(t.active, true)
        THEN PERFORM merchants.refuse('M2105');
    ELSIF COALESCE(c.state, l.state) <> 'open' OR COALESCE(c.expires_at, l.expires_at) <= at
        OR (c.kind = 'dynamic' AND merchants.in_payment(c.row_id, NULL))
        OR l.used_count + (SELECT count(*) FROM merchants.payment AS p WHERE p.link_row = l.row_id
            AND p.state = 'not_yet_received') >= l.uses THEN
        PERFORM merchants.refuse('M2106');
    END IF;
    RETURN jsonb_strip_nulls(jsonb_build_object('merchantId', m.id, 'shopId', s.id,
        'tillId', t.id, 'codeId', c.id, 'linkId', l.id, 'publicName', m.public_name,
        'logoRef', m.logo_ref, 'shopName', s.name, 'tillNumber', t.number,
        'category', m.category, 'walletId', m.wallet_id, 'atOnce', m.timing = 'immediate',
        'amount', merchants.money(m.currency, COALESCE(c.amount, l.amount)),
        'minAmount', merchants.money(m.currency, l.min_amount),
        'maxAmount', merchants.money(m.currency, l.max_amount), 'reference', c.reference,
        'method', merchants.word('METHOD', way),
        'expiresAt', merchants.moment(COALESCE(c.expires_at, l.expires_at)),
        'environment', merchants.word('ENVIRONMENT', COALESCE(l.environment, 'live')),
        'currency', m.currency, 'singleUse', COALESCE(c.kind = 'dynamic', false) OR COALESCE(l.uses = 1, false),
        'verified', m.kind <> 'micro', 'registeredDays',
        greatest(0, extract(day FROM at - m.created_at))::integer,
        'kind', merchants.word('KIND', m.kind), 'restricted', m.state = 'restricted'));
END $$;

-- What `movement` says about one payment to a shop, as often as it says it (MER-050, MER-054).
-- The place, the amounts and the state are those of the movement, never those of a caller.
CREATE FUNCTION merchants.note_payment(who jsonb, request jsonb, given jsonb)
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
BEGIN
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
    SELECT * INTO p FROM merchants.payment AS x WHERE x.movement_id = request->>'movementId'
        OR (request ? 'paymentId' AND x.id = (request->>'paymentId')::uuid);
    once := COALESCE(c.kind = 'dynamic', false) OR COALESCE(l.uses = 1, false);
    IF p.row_id IS NULL THEN
        -- Asked before money is taken: the code still has room. After it, the money is noted in
        -- any case, and a second payment of one code is reported.
        ready := m.state IN ('active', 'restricted') AND COALESCE(l.environment, 'live') = 'live'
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
                m.id, 'reason', 'paid_after_end'), at);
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

-- Codes, links and shifts whose time is over, a page at a time. What is being paid waits
-- (MER-014, MER-042).
CREATE FUNCTION merchants.expire(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    at timestamptz := (who->>'at')::timestamptz;
    page integer := (given->>'page')::integer;
    said jsonb;
BEGIN
    UPDATE merchants.code AS x SET state = 'expired' WHERE x.row_id IN (
        SELECT c.row_id FROM merchants.code AS c WHERE c.kind = 'dynamic' AND c.state = 'open'
            AND c.expires_at <= at AND NOT merchants.in_payment(c.row_id, NULL)
        ORDER BY c.expires_at, c.row_id LIMIT page FOR UPDATE SKIP LOCKED);
    UPDATE merchants.link AS x SET state = 'expired' WHERE x.row_id IN (
        SELECT l.row_id FROM merchants.link AS l WHERE l.state = 'open'
            AND l.expires_at <= at AND NOT merchants.in_payment(NULL, l.row_id)
        ORDER BY l.expires_at, l.row_id LIMIT page FOR UPDATE SKIP LOCKED);
    UPDATE merchants.shift AS x SET closed_at = at WHERE x.row_id IN (
        SELECT h.row_id FROM merchants.shift AS h WHERE h.closed_at IS NULL
            AND h.opened_at <= at - make_interval(secs => (given->>'shiftSeconds')::integer)
        ORDER BY h.opened_at, h.row_id LIMIT page FOR UPDATE SKIP LOCKED);
    WITH later AS (UPDATE merchants.merchant AS x SET timing = x.timing_after WHERE x.row_id IN (
        SELECT m.row_id FROM merchants.merchant AS m WHERE m.timing = 'delayed'
            AND m.state = 'active' AND m.first_payment_at
                <= at - make_interval(secs => (given->>'newSeconds')::integer)
        ORDER BY m.first_payment_at LIMIT page FOR UPDATE SKIP LOCKED) RETURNING x.*)
    SELECT COALESCE(jsonb_agg(merchants.state_event(l, l.state)), '[]') INTO said FROM later AS l;
    RETURN QUERY SELECT '{}'::jsonb, said;
END $$;
