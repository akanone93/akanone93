-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Online shops: keys, signed calls, online payments and notices (MER-090 to MER-099), then the
-- pages and reports, and the rights of the roles.

CREATE TABLE merchants.api_key (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    shop_row bigint NOT NULL REFERENCES merchants.shop,
    environment text NOT NULL CHECK (environment IN ('test', 'live')),
    name text NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
    -- Only the public half. The private one never comes here.
    public_key text NOT NULL CHECK (length(public_key) BETWEEN 40 AND 1000),
    fingerprint text NOT NULL UNIQUE CHECK (fingerprint ~ '^[0-9a-f]{64}$'),
    scopes text[] NOT NULL CHECK (cardinality(scopes) > 0
        AND scopes <@ '{create,read,cancel,refund,report}'),
    addresses inet[] NOT NULL CHECK (cardinality(addresses) <= 50),
    return_addresses text[] NOT NULL CHECK (cardinality(return_addresses) <= 10),
    per_minute integer NOT NULL CHECK (per_minute BETWEEN 1 AND 10000),
    payment_limit bigint NOT NULL CHECK (payment_limit > 0),
    day_limit bigint NOT NULL CHECK (day_limit >= payment_limit),
    valid_from timestamptz NOT NULL,
    valid_to timestamptz NOT NULL CHECK (valid_to > valid_from),
    approved_by text NOT NULL,
    last_used_at timestamptz,
    revoked_at timestamptz
);
CREATE INDEX key_of_shop ON merchants.api_key (shop_row, environment, row_id);
CREATE FUNCTION merchants.guard_key() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.revoked_at IS NOT NULL OR NEW.valid_to > OLD.valid_to
        OR to_jsonb(NEW) - '{valid_to,last_used_at,revoked_at,cause_id}'::text[]
        <> to_jsonb(OLD) - '{valid_to,last_used_at,revoked_at,cause_id}'::text[] THEN
        RAISE EXCEPTION 'a key is only used and ended' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_key BEFORE UPDATE ON merchants.api_key
    FOR EACH ROW EXECUTE FUNCTION merchants.guard_key();
SELECT kit.keep('merchants.api_key', 'state');
ALTER TABLE merchants.link ADD FOREIGN KEY (key_row) REFERENCES merchants.api_key;
ALTER TABLE merchants.refund ADD FOREIGN KEY (key_row) REFERENCES merchants.api_key;
CREATE INDEX link_of_key ON merchants.link (key_row, created_at) WHERE key_row IS NOT NULL;

-- Every signed call once, for as long as it could be sent again; and the calls of a minute.
CREATE TABLE merchants.signed_call (
    cause_id uuid NOT NULL,
    key_row bigint NOT NULL REFERENCES merchants.api_key,
    nonce text NOT NULL CHECK (nonce ~ '^[A-Za-z0-9_.~=-]{16,100}$'),
    at timestamptz NOT NULL,
    PRIMARY KEY (key_row, nonce)
);
CREATE INDEX signed_call_at ON merchants.signed_call (at);
CREATE INDEX signed_call_of_key ON merchants.signed_call (key_row, at);
SELECT kit.keep('merchants.signed_call', 'passing');

CREATE TABLE merchants.webhook (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    shop_row bigint NOT NULL REFERENCES merchants.shop,
    environment text NOT NULL CHECK (environment IN ('test', 'live')),
    address text NOT NULL CHECK (address ~ '^https://[!-~]+$' AND length(address) <= 500),
    events text[] NOT NULL CHECK (cardinality(events) BETWEEN 1 AND 20),
    active boolean NOT NULL,
    UNIQUE (shop_row, environment)
);
SELECT kit.keep('merchants.webhook', 'state');

CREATE TABLE merchants.webhook_delivery (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id text NOT NULL UNIQUE CHECK (id ~ '^evt_[0-9a-z]{26}$'),
    webhook_row bigint NOT NULL REFERENCES merchants.webhook,
    content text NOT NULL,
    attempts integer NOT NULL DEFAULT 0,
    next_at timestamptz NOT NULL,
    last_status integer,
    state text NOT NULL DEFAULT 'pending' CHECK (state IN ('pending', 'delivered', 'failed')),
    created_at timestamptz NOT NULL
);
CREATE INDEX delivery_due ON merchants.webhook_delivery (next_at, row_id) WHERE state = 'pending';
CREATE INDEX delivery_of_webhook ON merchants.webhook_delivery (webhook_row, state, created_at);
CREATE FUNCTION merchants.guard_delivery() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.id <> OLD.id OR NEW.content <> OLD.content OR NEW.webhook_row <> OLD.webhook_row
        OR OLD.state = 'delivered' THEN
        RAISE EXCEPTION 'a notice keeps its content' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_delivery BEFORE UPDATE ON merchants.webhook_delivery
    FOR EACH ROW EXECUTE FUNCTION merchants.guard_delivery();
SELECT kit.keep('merchants.webhook_delivery', 'state');

-- A notice about one change of an online payment, in the transaction of the change (MER-095).
CREATE FUNCTION merchants.notice(link bigint, event text, called text, at timestamptz)
RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO merchants.webhook_delivery (id, webhook_row, content, next_at, created_at)
    SELECT called, w.row_id, jsonb_strip_nulls(jsonb_build_object('id', called, 'type', event,
        'timestamp', merchants.moment(at), 'data', jsonb_build_object('paymentId', l.id,
            'orderReference', l.order_reference, 'state', l.state, 'environment', l.environment,
            'amount', merchants.money(m.currency, l.amount),
            'refundedTotal', merchants.money(m.currency, COALESCE((SELECT sum(p.refunded)
                FROM merchants.payment AS p WHERE p.link_row = l.row_id), 0)))))::text, at, at
    FROM merchants.link AS l JOIN merchants.shop AS s ON s.row_id = l.shop_row
        JOIN merchants.merchant AS m ON m.row_id = s.merchant_row
        JOIN merchants.webhook AS w ON w.shop_row = s.row_id AND w.environment = l.environment
    WHERE l.row_id = link AND l.kind = 'online' AND w.active AND event = ANY (w.events)
$$;
CREATE FUNCTION merchants.notice_payment() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    what text := CASE WHEN TG_TABLE_NAME = 'link' THEN 'payment.' || NEW.state
        ELSE 'payment.failed' END;
    row_of bigint;
BEGIN
    IF TG_TABLE_NAME = 'link' THEN row_of := NEW.row_id;
    ELSE row_of := NEW.link_row; END IF;
    PERFORM merchants.notice(row_of, what, merchants.event_id(now()), now());
    RETURN NULL;
END $$;
-- An ID of an event as the programs make them: time first, then chance.
CREATE FUNCTION merchants.event_id(at timestamptz) RETURNS text
LANGUAGE plpgsql VOLATILE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    alphabet constant text := '0123456789abcdefghjkmnpqrstvwxyz';
    raw bytea := decode(lpad(to_hex((extract(epoch FROM at) * 1000)::bigint), 12, '0'), 'hex')
        || substr(uuid_send(gen_random_uuid()), 1, 6) || substr(uuid_send(gen_random_uuid()), 1, 4);
    bits bit varying := B'00';
    text_of text := '';
BEGIN
    raw := set_byte(raw, 6, (get_byte(raw, 6) & 15) | 112);
    raw := set_byte(raw, 8, (get_byte(raw, 8) & 63) | 128);
    FOR i IN 0..15 LOOP bits := bits || get_byte(raw, i)::bit(8); END LOOP;
    FOR i IN 0..25 LOOP
        text_of := text_of || substr(alphabet,
            substring(bits FROM i * 5 + 1 FOR 5)::bit(5)::integer + 1, 1);
    END LOOP;
    RETURN 'evt_' || text_of;
END $$;
CREATE TRIGGER notice_link AFTER UPDATE OF state ON merchants.link
    FOR EACH ROW WHEN (NEW.kind = 'online' AND NEW.state <> OLD.state)
    EXECUTE FUNCTION merchants.notice_payment();
CREATE TRIGGER notice_failed AFTER UPDATE OF state ON merchants.payment
    FOR EACH ROW WHEN (NEW.link_row IS NOT NULL AND NEW.state = 'not_paid'
        AND OLD.state = 'not_yet_received')
    EXECUTE FUNCTION merchants.notice_payment();
CREATE FUNCTION merchants.notice_refund() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    -- After the payment shows the sum: this trigger waits for the end of the transaction.
    PERFORM merchants.notice(p.link_row, 'refund.' || NEW.state, merchants.event_id(now()), now())
        FROM merchants.payment AS p WHERE p.row_id = NEW.payment_row AND p.link_row IS NOT NULL;
    RETURN NULL;
END $$;
CREATE CONSTRAINT TRIGGER notice_refund AFTER UPDATE ON merchants.refund
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (NEW.state <> OLD.state)
    EXECUTE FUNCTION merchants.notice_refund();

CREATE FUNCTION merchants.key_json(k merchants.api_key, at timestamptz) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', k.id, 'shopId', s.id,
        'environment', merchants.word('ENVIRONMENT', k.environment), 'name', k.name,
        'fingerprint', k.fingerprint, 'scopes', (SELECT jsonb_agg(merchants.word('SCOPE', x))
            FROM unnest(k.scopes) AS x), 'addresses', (SELECT COALESCE(jsonb_agg(abbrev(x)), '[]')
            FROM unnest(k.addresses) AS x), 'requestsPerMinute', k.per_minute,
        'paymentLimit', merchants.money(m.currency, k.payment_limit),
        'dayLimit', merchants.money(m.currency, k.day_limit),
        'validFrom', merchants.moment(k.valid_from), 'validTo', merchants.moment(k.valid_to),
        'lastUsedAt', merchants.moment(k.last_used_at), 'state', merchants.word('KEY_STATE',
            CASE WHEN k.revoked_at IS NOT NULL THEN 'revoked' WHEN k.valid_to <= at THEN 'expired'
                ELSE 'active' END)))
    FROM merchants.shop AS s JOIN merchants.merchant AS m ON m.row_id = s.merchant_row
    WHERE s.row_id = k.shop_row
$$;
CREATE FUNCTION merchants.webhook_json(w merchants.webhook) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('id', w.id, 'shopId', (SELECT s.id FROM merchants.shop AS s
            WHERE s.row_id = w.shop_row),
        'environment', merchants.word('ENVIRONMENT', w.environment), 'address', w.address,
        'events', to_jsonb(w.events), 'active', w.active,
        'pending', count(*) FILTER (WHERE d.state = 'pending'),
        'delivered', count(*) FILTER (WHERE d.state = 'delivered'),
        'failed', count(*) FILTER (WHERE d.state = 'failed'))
    FROM (SELECT x.state FROM merchants.webhook_delivery AS x WHERE x.webhook_row = w.row_id) AS d
$$;

CREATE FUNCTION merchants.end_keys(merchant bigint) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE merchants.api_key AS k SET revoked_at = now() FROM merchants.shop AS s
        WHERE s.row_id = k.shop_row AND s.merchant_row = merchant AND k.revoked_at IS NULL;
    UPDATE merchants.webhook AS w SET active = false FROM merchants.shop AS s
        WHERE s.row_id = w.shop_row AND s.merchant_row = merchant;
$$;

-- A second key shortens the first to the time of overlap, so that there is no gap and no
-- forgotten key (MER-092).
CREATE FUNCTION merchants.create_key(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    at timestamptz := (who->>'at')::timestamptz;
    s merchants.shop := merchants.shop_of(request->>'merchantId', request->>'shopId');
    m merchants.merchant := merchants.enter(who, request->>'merchantId', s.row_id, true);
    k merchants.api_key;
    place text := merchants.plain('ENVIRONMENT', request->>'environment');
    -- Both keys work from the begin of the new one until the end of the overlap (MER-092).
    ends timestamptz := COALESCE((request->>'validFrom')::timestamptz, at)
        + make_interval(secs => (given->>'overlapSeconds')::integer);
BEGIN
    PERFORM merchants.must(m, 'grow');
    IF (SELECT count(*) FROM merchants.api_key AS x WHERE x.shop_row = s.row_id
        AND x.environment = place AND x.revoked_at IS NULL AND x.valid_to > at) >= 2 THEN
        PERFORM merchants.refuse('MF014');
    END IF;
    UPDATE merchants.api_key AS x SET valid_to = ends
        WHERE x.shop_row = s.row_id AND x.environment = place AND x.revoked_at IS NULL
            AND x.valid_to > ends AND x.valid_from < ends;
    INSERT INTO merchants.api_key (shop_row, environment, name, public_key, fingerprint, scopes,
        addresses, return_addresses, per_minute, payment_limit, day_limit, valid_from, valid_to,
        approved_by)
    VALUES (s.row_id, place, request->>'name', request->>'publicKey',
        encode(sha256(decode(request->>'publicKey', 'base64')), 'hex'),
        (SELECT array_agg(DISTINCT merchants.plain('SCOPE', x))
            FROM unnest(merchants.texts(request->'scopes')) AS x),
        merchants.texts(request->'addresses')::inet[], merchants.texts(request->'returnAddresses'),
        (request->>'requestsPerMinute')::integer,
        merchants.minor(m.currency, request->'paymentLimit'),
        merchants.minor(m.currency, request->'dayLimit'),
        COALESCE((request->>'validFrom')::timestamptz, at), (request->>'validTo')::timestamptz,
        who->>'person') RETURNING * INTO k;
    RETURN QUERY SELECT jsonb_build_object('key', merchants.key_json(k, at)), '[]'::jsonb;
EXCEPTION WHEN check_violation OR unique_violation OR not_null_violation
    OR invalid_text_representation OR invalid_parameter_value THEN
    PERFORM merchants.refuse('MF014');
END $$;

CREATE FUNCTION merchants.revoke_key(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.enter(who, request->>'merchantId', NULL, false);
    k merchants.api_key;
BEGIN
    UPDATE merchants.api_key AS x SET revoked_at = (who->>'at')::timestamptz
    FROM merchants.shop AS s WHERE s.row_id = x.shop_row AND s.merchant_row = m.row_id
        AND x.id = (request->>'keyId')::uuid AND x.revoked_at IS NULL RETURNING x.* INTO k;
    IF k.row_id IS NULL THEN PERFORM merchants.refuse('MNONE'); END IF;
    RETURN QUERY SELECT jsonb_build_object('key', merchants.key_json(k,
        (who->>'at')::timestamptz)), '[]'::jsonb;
END $$;

CREATE FUNCTION merchants.put_webhook(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    s merchants.shop := merchants.shop_of(request->>'merchantId', request->>'shopId');
    m merchants.merchant := merchants.enter(who, request->>'merchantId', s.row_id, true);
    w merchants.webhook;
BEGIN
    PERFORM merchants.must(m, 'keep');
    IF NOT merchants.texts(request->'events') <@ '{payment.paid,payment.failed,payment.expired,'
        'payment.cancelled,payment.void,refund.done,refund.refused}'::text[] THEN
        PERFORM merchants.refuse('MF015');
    END IF;
    INSERT INTO merchants.webhook AS x (shop_row, environment, address, events, active)
    VALUES (s.row_id, merchants.plain('ENVIRONMENT', request->>'environment'),
        request->>'address', merchants.texts(request->'events'),
        COALESCE((request->>'active')::boolean, false))
    ON CONFLICT (shop_row, environment) DO UPDATE SET address = excluded.address,
        events = excluded.events, active = excluded.active RETURNING * INTO w;
    RETURN QUERY SELECT jsonb_build_object('webhook', merchants.webhook_json(w)), '[]'::jsonb;
EXCEPTION WHEN check_violation THEN
    PERFORM merchants.refuse('MF015');
END $$;

CREATE FUNCTION merchants.repeat_notices(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    at timestamptz := (who->>'at')::timestamptz;
    w merchants.webhook;
    m merchants.merchant;
    number bigint;
BEGIN
    SELECT x.* INTO w FROM merchants.webhook AS x JOIN merchants.shop AS s ON s.row_id = x.shop_row
        JOIN merchants.merchant AS y ON y.row_id = s.merchant_row
        WHERE x.id = (request->>'webhookId')::uuid AND y.id = request->>'merchantId';
    m := merchants.enter(who, request->>'merchantId', w.shop_row, false);
    IF w.row_id IS NULL THEN PERFORM merchants.refuse('MNONE'); END IF;
    UPDATE merchants.webhook_delivery AS d SET state = 'pending', attempts = 0, next_at = at
        WHERE d.webhook_row = w.row_id AND d.state = 'failed' AND d.created_at
            > at - make_interval(secs => (given->>'keptSeconds')::integer);
    GET DIAGNOSTICS number = ROW_COUNT;
    RETURN QUERY SELECT jsonb_build_object('repeated', number), '[]'::jsonb;
END $$;

-- The end of one attempt to deliver (MER-095).
CREATE FUNCTION merchants.delivered(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE merchants.webhook_delivery AS d SET attempts = d.attempts + 1,
        last_status = (request->>'status')::integer,
        state = CASE WHEN (request->>'good')::boolean THEN 'delivered'
            WHEN given->'schedule'->>(d.attempts) IS NULL THEN 'failed' ELSE 'pending' END,
        next_at = (who->>'at')::timestamptz + make_interval(secs => COALESCE(
            (given->'schedule'->>(d.attempts))::integer, 0))
    WHERE d.id = request->>'id' AND d.state = 'pending'
        AND d.attempts = (request->>'attempts')::integer;
    SELECT '{}'::jsonb, '[]'::jsonb
$$;

-- A signed call that the caller has verified: the key is in force, the time is near, the address
-- is allowed, and the same call never came before (MER-090, MER-091, MER-098).
CREATE FUNCTION merchants.take_call(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    here timestamptz := (who->>'at')::timestamptz;
    k merchants.api_key;
    m merchants.merchant;
    signed timestamptz := (request->>'signedAt')::timestamptz;
BEGIN
    SELECT * INTO k FROM merchants.api_key AS x WHERE x.fingerprint = request->>'fingerprint'
        FOR NO KEY UPDATE;
    SELECT y.* INTO m FROM merchants.shop AS s JOIN merchants.merchant AS y
        ON y.row_id = s.merchant_row WHERE s.row_id = k.shop_row AND s.active;
    IF k.row_id IS NULL OR k.revoked_at IS NOT NULL OR k.valid_from > here OR k.valid_to <= here
        OR m.row_id IS NULL OR m.state NOT IN ('active', 'restricted')
        OR abs(extract(epoch FROM here - signed)) > (given->>'window')::integer
        OR (cardinality(k.addresses) > 0
            AND NOT EXISTS (SELECT FROM unnest(k.addresses) AS a
                WHERE (request->>'address')::inet <<= a)) THEN
        PERFORM merchants.refuse('M2114');
    END IF;
    INSERT INTO merchants.signed_call (key_row, nonce, at)
    VALUES (k.row_id, request->>'nonce', here) ON CONFLICT DO NOTHING;
    IF NOT FOUND THEN PERFORM merchants.refuse('M2114');
    ELSIF (SELECT count(*) FROM merchants.signed_call AS c WHERE c.key_row = k.row_id
        AND c.at > here - interval '1 minute') > k.per_minute THEN
        PERFORM merchants.refuse('MRATE');
    END IF;
    UPDATE merchants.api_key AS x SET last_used_at = here WHERE x.row_id = k.row_id;
    RETURN QUERY SELECT jsonb_build_object('shopId', (SELECT s.id FROM merchants.shop AS s
        WHERE s.row_id = k.shop_row), 'key', k.id, 'environment', k.environment,
        'scopes', to_jsonb(k.scopes)), '[]'::jsonb;
EXCEPTION WHEN check_violation OR invalid_text_representation THEN
    PERFORM merchants.refuse('M2114');
END $$;

-- The key behind an operation of an online shop, still in force, with this scope.
CREATE FUNCTION merchants.keyed(who jsonb, scope text, OUT k merchants.api_key,
    OUT m merchants.merchant)
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    at timestamptz := (who->>'at')::timestamptz;
BEGIN
    SELECT x.* INTO k FROM merchants.api_key AS x JOIN merchants.shop AS s
        ON s.row_id = x.shop_row WHERE x.id = (who->>'key')::uuid AND s.id = who->>'shop';
    SELECT y.* INTO m FROM merchants.merchant AS y WHERE y.row_id = (
        SELECT s.merchant_row FROM merchants.shop AS s WHERE s.row_id = k.shop_row);
    IF k.row_id IS NULL OR k.revoked_at IS NOT NULL OR k.valid_to <= at
        OR NOT scope = ANY (k.scopes) THEN PERFORM merchants.refuse('M2114');
    END IF;
END $$;

CREATE FUNCTION merchants.online_json(l merchants.link) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('paymentId', l.id,
        'orderReference', l.order_reference, 'state', merchants.word('CODE_STATE', l.state),
        'amount', merchants.money(m.currency, l.amount), 'reference', p.reference,
        'paidAt', merchants.moment(p.final_at), 'fee', merchants.money(m.currency, p.fee),
        'net', merchants.money(m.currency, p.amount + p.tip - p.fee - p.tax),
        'refundedTotal', merchants.money(m.currency, COALESCE(p.refunded, 0))))
    FROM merchants.shop AS s JOIN merchants.merchant AS m ON m.row_id = s.merchant_row
        LEFT JOIN merchants.payment AS p ON p.link_row = l.row_id
            AND p.state NOT IN ('not_yet_received', 'not_paid') WHERE s.row_id = l.shop_row
    ORDER BY p.row_id LIMIT 1
$$;

-- A payment of the test shop: no movement, no money. The last two digits of the amount choose the
-- end: 01 fails, 02 stays unclear, everything else succeeds (MER-099).
CREATE FUNCTION merchants.play(l merchants.link, m merchants.merchant, given jsonb,
    at timestamptz) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    p merchants.payment;
BEGIN
    INSERT INTO merchants.payment (merchant_row, shop_row, link_row, environment, method, single,
        amount, order_reference, state, started_at)
    VALUES (m.row_id, l.shop_row, l.row_id, 'test', 'online', true, l.amount, l.order_reference,
        'not_yet_received', at) RETURNING * INTO p;
    IF l.amount % 100 = 1 THEN
        UPDATE merchants.payment AS x SET state = 'not_paid', final_at = at WHERE x.row_id = p.row_id;
    ELSIF l.amount % 100 <> 2 THEN
        UPDATE merchants.payment AS x SET state = 'received', final_at = at,
            receipt_code = given->>'receipt'
            WHERE x.row_id = p.row_id;
        UPDATE merchants.link AS x SET used_count = 1, paid_total = x.amount, state = 'paid'
            WHERE x.row_id = l.row_id;
    END IF;
END $$;

CREATE FUNCTION merchants.create_online(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    at timestamptz := (who->>'at')::timestamptz;
    x record := merchants.keyed(who, 'create');
    k merchants.api_key := x.k;
    m merchants.merchant := x.m;
    l merchants.link;
    fresh boolean;
    sum bigint := merchants.minor(m.currency, request->'amount');
BEGIN
    PERFORM merchants.must(m, 'sell');
    PERFORM FROM merchants.api_key AS y WHERE y.row_id = k.row_id FOR NO KEY UPDATE;
    IF NOT regexp_replace(request->>'returnAddress', '[?#].*$', '') = ANY (k.return_addresses) THEN
        PERFORM merchants.refuse('MF016');
    END IF;
    INSERT INTO merchants.link (id, shop_row, kind, environment, uses, amount, expires_at,
        order_reference, description, return_address, language, key_row, created_at)
    VALUES (given->'ids'->>'link', k.shop_row, 'online', k.environment, 1, sum,
        (given->>'expiresAt')::timestamptz, request->>'orderReference', request->>'description',
        request->>'returnAddress', request->>'language', k.row_id, at)
    ON CONFLICT (shop_row, environment, order_reference) WHERE kind = 'online' DO NOTHING
    RETURNING * INTO l;
    fresh := l.row_id IS NOT NULL;
    IF NOT fresh THEN
        SELECT * INTO l FROM merchants.link AS y WHERE y.shop_row = k.shop_row
            AND y.environment = k.environment AND y.order_reference = request->>'orderReference'
            AND y.kind = 'online';
        IF l.amount <> sum OR l.description IS DISTINCT FROM request->>'description'
            OR l.return_address <> request->>'returnAddress' OR l.language <> request->>'language'
        THEN PERFORM merchants.refuse('M2113'); END IF;
    ELSIF sum > k.payment_limit OR (SELECT sum(y.amount) FROM merchants.link AS y
        WHERE y.key_row = k.row_id AND y.created_at >= date_trunc('day', at, given->>'zone'))
        > k.day_limit THEN
        PERFORM merchants.refuse('M2115');
    END IF;
    IF fresh AND k.environment = 'test' THEN PERFORM merchants.play(l, m, given, at); END IF;
    RETURN QUERY SELECT jsonb_build_object('paymentId', l.id, 'checkoutAddress', given->>'web' || l.id,
        'state', merchants.word('CODE_STATE', l.state),
        'expiresAt', merchants.moment(l.expires_at)), '[]'::jsonb;
EXCEPTION WHEN check_violation THEN
    PERFORM merchants.refuse('MF001');
END $$;

CREATE FUNCTION merchants.online_link(k merchants.api_key, request jsonb) RETURNS merchants.link
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT l FROM merchants.link AS l WHERE l.shop_row = k.shop_row AND l.kind = 'online'
        AND l.environment = k.environment AND (l.id = request->>'paymentId'
            OR l.order_reference = request->>'orderReference') LIMIT 1
$$;
CREATE FUNCTION merchants.get_online(who jsonb, request jsonb, given jsonb)
RETURNS jsonb
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    x record := merchants.keyed(who, 'read');
    l merchants.link := merchants.online_link(x.k, request);
BEGIN
    IF l.row_id IS NULL OR (request ? 'paymentId') = (request ? 'orderReference') THEN
        PERFORM merchants.refuse('MNONE');
    END IF;
    RETURN jsonb_build_object('payment', merchants.online_json(l));
END $$;
CREATE FUNCTION merchants.cancel_online(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    x record := merchants.keyed(who, 'cancel');
    l merchants.link := merchants.online_link(x.k, request);
BEGIN
    IF l.row_id IS NULL THEN PERFORM merchants.refuse('MNONE'); END IF;
    SELECT * INTO l FROM merchants.link AS y WHERE y.row_id = l.row_id FOR UPDATE;
    IF l.state <> 'open' OR merchants.in_payment(NULL, l.row_id) THEN
        PERFORM merchants.refuse('M2106');
    END IF;
    UPDATE merchants.link AS y SET state = 'cancelled' WHERE y.row_id = l.row_id;
    RETURN QUERY SELECT jsonb_build_object('state', 'MERCHANT_CODE_STATE_CANCELLED'), '[]'::jsonb;
END $$;

-- The refund of an online payment under the authority of the key (MER-096). The same reference
-- again is the same refund.
CREATE FUNCTION merchants.refund_online(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    at timestamptz := (who->>'at')::timestamptz;
    x record := merchants.keyed(who, 'refund');
    k merchants.api_key := x.k;
    m merchants.merchant := x.m;
    l merchants.link := merchants.online_link(k, request);
    p merchants.payment;
    r merchants.refund;
    sum_asked bigint := merchants.minor(m.currency, request->'amount');
BEGIN
    PERFORM merchants.must(m, 'keep');
    IF m.state = 'suspended' THEN PERFORM merchants.refuse('M2105'); END IF;
    PERFORM FROM merchants.api_key AS y WHERE y.row_id = k.row_id FOR NO KEY UPDATE;
    SELECT * INTO p FROM merchants.payment AS y WHERE y.link_row = l.row_id
        AND y.state NOT IN ('not_yet_received', 'not_paid') ORDER BY y.row_id LIMIT 1;
    IF p.row_id IS NULL THEN PERFORM merchants.refuse('MNONE'); END IF;
    SELECT * INTO r FROM merchants.refund AS y WHERE y.key_row = k.row_id
        AND y.refund_reference = request->>'refundReference';
    IF r.row_id IS NOT NULL THEN
        IF r.payment_row <> p.row_id OR r.amount <> sum_asked THEN
            PERFORM merchants.refuse('M2113');
        END IF;
    ELSE
        IF sum_asked <= 0 THEN PERFORM merchants.refuse('MF001');
        ELSIF p.final_at <= at - make_interval(secs => (given->>'periodSeconds')::integer) THEN
            PERFORM merchants.refuse('M2108');
        ELSIF sum_asked > k.payment_limit OR COALESCE((SELECT sum(y.amount)
            FROM merchants.refund AS y WHERE y.key_row = k.row_id AND y.state <> 'refused'
                AND y.created_at >= date_trunc('day', at, given->>'zone')), 0)
            > k.day_limit - sum_asked THEN PERFORM merchants.refuse('M2107');
        END IF;
        INSERT INTO merchants.refund (payment_row, amount, key_row, refund_reference, reason_code,
            created_at, ends_at)
        VALUES (p.row_id, sum_asked, k.row_id, request->>'refundReference', 'online', at,
            'infinity') RETURNING * INTO r;
        IF p.environment = 'test' THEN
            UPDATE merchants.refund AS y SET state = 'done', final_at = at,
                movement_id = given->'ids'->>'movement' WHERE y.row_id = r.row_id RETURNING * INTO r;
            UPDATE merchants.payment AS y SET refunded = y.refunded + r.amount, state = CASE
                WHEN y.refunded + r.amount = y.amount + y.tip THEN 'refunded' ELSE 'refunded_part'
                END WHERE y.row_id = p.row_id RETURNING * INTO p;
        ELSIF sum_asked > (given->>'unsettled')::bigint + (given->>'wallet')::bigint THEN
            PERFORM merchants.refuse('M2109');
        END IF;
    END IF;
    RETURN QUERY SELECT jsonb_strip_nulls(jsonb_build_object('refundId', r.id,
        'refundMovementId', CASE WHEN p.environment = 'live' THEN r.movement_id END,
        'state', merchants.word('REFUND_STATE', r.state),
        'refundedTotal', merchants.money(m.currency, p.refunded))), '[]'::jsonb;
END $$;

-- What the page behind an address shows. An address that nobody knows is like one that has ended
-- (MER-045).
CREATE FUNCTION merchants.checkout(address_of text, at timestamptz) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('linkId', l.id, 'publicName', m.public_name,
        'logoRef', m.logo_ref, 'shopName', s.name, 'amount', merchants.money(m.currency, l.amount),
        'minAmount', merchants.money(m.currency, l.min_amount),
        'maxAmount', merchants.money(m.currency, l.max_amount), 'description', l.description,
        'state', merchants.word('CODE_STATE', CASE WHEN l.state = 'open' AND l.expires_at <= at
            AND NOT merchants.in_payment(NULL, l.row_id) THEN 'expired' ELSE l.state END),
        'expiresAt', merchants.moment(l.expires_at), 'returnAddress', CASE WHEN l.kind = 'online'
            AND l.state <> 'open' THEN l.return_address END,
        'orderReference', CASE WHEN l.kind = 'online' AND l.state <> 'open'
            THEN l.order_reference END,
        'language', l.language, 'environment', merchants.word('ENVIRONMENT', l.environment),
        'category', m.category, 'currency', m.currency))
    FROM merchants.link AS l JOIN merchants.shop AS s ON s.row_id = l.shop_row
        JOIN merchants.merchant AS m ON m.row_id = s.merchant_row
    -- A link that has ended is as unknown as one that never was (MER-045).
    WHERE l.id = address_of AND m.state IN ('active', 'restricted') AND (l.kind = 'online'
        OR l.state = 'paid' OR (l.state = 'open' AND (l.expires_at > at
            OR merchants.in_payment(NULL, l.row_id))))
$$;

-- Rows for the same groups as the payments themselves give, a page at a time (MER-072).
CREATE FUNCTION merchants.group_of(p merchants.payment, way text, zone text) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE way
        WHEN 'shop' THEN (SELECT s.id FROM merchants.shop AS s WHERE s.row_id = p.shop_row)
        WHEN 'till' THEN COALESCE((SELECT t.id FROM merchants.till AS t
            WHERE t.row_id = p.till_row), 'none')
        WHEN 'shift' THEN COALESCE((SELECT h.id::text FROM merchants.shift AS h
            WHERE h.row_id = p.shift_row), 'none')
        WHEN 'person' THEN COALESCE((SELECT h.party_id FROM merchants.shift AS h
            WHERE h.row_id = p.shift_row), 'none')
        WHEN 'method' THEN p.method
        WHEN 'hour' THEN to_char(p.final_at AT TIME ZONE zone, 'HH24')
        WHEN 'day' THEN to_char(p.final_at AT TIME ZONE zone, 'YYYY-MM-DD')
        WHEN 'month' THEN to_char(p.final_at AT TIME ZONE zone, 'YYYY-MM') END
$$;
CREATE FUNCTION merchants.report(who jsonb, request jsonb, given jsonb) RETURNS jsonb
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.reader(who, request);
    shop bigint := (SELECT s.row_id FROM merchants.shop AS s WHERE s.id = request->>'shopId'
        AND s.merchant_row = m.row_id);
    till bigint := (SELECT t.row_id FROM merchants.till AS t WHERE t.id = request->>'tillId');
    way text := merchants.plain('REPORT_GROUP', request->>'group');
    zone text := given->>'zone';
    first timestamptz := (request->>'fromDate')::timestamp AT TIME ZONE zone;
    last timestamptz := ((request->>'toDate')::date + 1)::timestamp AT TIME ZONE zone;
    after text := COALESCE(request->>'pageToken', '');
    page integer := (given->>'page')::integer;
    answer jsonb;
BEGIN
    IF request ? 'shopId' AND shop IS NULL THEN PERFORM merchants.refuse('MNONE'); END IF;
    IF last <= first OR last > first + interval '400 days' THEN PERFORM merchants.refuse('MF017');
    END IF;
    WITH seen AS (SELECT p AS row, merchants.group_of(p, way, zone) AS key
        FROM merchants.payment AS p WHERE p.merchant_row = m.row_id AND p.final_at >= first
            AND p.final_at < last AND p.environment = 'live' AND p.state <> 'not_paid'
            AND (shop IS NULL OR p.shop_row = shop) AND (till IS NULL OR p.till_row = till)
            AND merchants.sees_report(who, p)),
    sums AS (SELECT s.key, count(*) AS payments, sum((s.row).amount) AS gross,
            sum((s.row).tip) AS tips, sum((s.row).fee) AS fees, sum((s.row).tax) AS taxes,
            sum((s.row).refunded) AS refunds FROM seen AS s GROUP BY GROUPING SETS ((s.key), ())),
    paged AS (SELECT * FROM sums AS s WHERE s.key IS NOT NULL AND s.key > after
        ORDER BY s.key LIMIT page + 1)
    SELECT jsonb_strip_nulls(jsonb_build_object('rows', COALESCE((SELECT jsonb_agg(
            merchants.report_row(g.key, g.payments, g.gross, g.tips, g.fees, g.taxes, g.refunds,
                m.currency) ORDER BY g.key) FROM (SELECT * FROM paged ORDER BY key LIMIT page)
                    AS g), '[]'),
        'total', (SELECT merchants.report_row('all', g.payments, COALESCE(g.gross, 0),
            COALESCE(g.tips, 0), COALESCE(g.fees, 0), COALESCE(g.taxes, 0),
            COALESCE(g.refunds, 0), m.currency) FROM sums AS g WHERE g.key IS NULL),
        'returningPayers', (SELECT count(*) FROM (SELECT FROM seen AS s
            WHERE (s.row).payer IS NOT NULL GROUP BY (s.row).payer HAVING count(*) > 1) AS r),
        'bestHour', (SELECT h.hour FROM (SELECT extract(hour FROM (s.row).final_at
                AT TIME ZONE zone)::integer AS hour, sum((s.row).amount) AS total
            FROM seen AS s GROUP BY 1) AS h ORDER BY h.total DESC, h.hour LIMIT 1),
        'nextPageToken', (SELECT max(g.key) FROM (SELECT * FROM paged ORDER BY key LIMIT page)
            AS g WHERE (SELECT count(*) FROM paged) > page))) INTO answer;
    RETURN answer;
END $$;
