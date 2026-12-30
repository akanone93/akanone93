-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Application, shops, tills, persons and shifts (MER-001 to MER-021). Each operation takes three
-- values: `who` asks (person or staff, the rights that open the operation, the instant), the
-- request as the interface writes it, and what the module knows from settings and new IDs.

CREATE FUNCTION merchants.refuse(code text) RETURNS void
LANGUAGE plpgsql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    RAISE EXCEPTION 'refused' USING ERRCODE = code;
END $$;

CREATE FUNCTION merchants.word(kind text, value text) RETURNS text
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT 'MERCHANT_' || kind || '_' || upper(value)
$$;
CREATE FUNCTION merchants.plain(kind text, value text) RETURNS text
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT lower(substr(value, length('MERCHANT_' || kind || '_') + 1))
$$;
CREATE FUNCTION merchants.moment(value timestamptz) RETURNS text
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT to_char(value AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
$$;
CREATE FUNCTION merchants.money(currency text, minor numeric) RETURNS jsonb
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE WHEN minor IS NOT NULL THEN
        jsonb_build_object('currencyCode', currency, 'minorUnits', minor::bigint::text) END
$$;
-- An amount of the request in the currency of the merchant.
CREATE FUNCTION merchants.minor(currency text, value jsonb) RETURNS bigint
LANGUAGE plpgsql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF value IS NULL OR value = 'null' THEN RETURN NULL; END IF;
    IF value->>'currencyCode' IS DISTINCT FROM currency
        OR COALESCE((value->>'minorUnits')::bigint, 0) < 0 THEN
        PERFORM merchants.refuse('MF001');
    END IF;
    -- A 0 does not travel in a request.
    RETURN COALESCE((value->>'minorUnits')::bigint, 0);
END $$;
CREATE FUNCTION merchants.texts(value jsonb) RETURNS text[]
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT COALESCE(array_agg(t.item ORDER BY t.place), '{}')
    FROM jsonb_array_elements_text(COALESCE(NULLIF(value, 'null'), '[]'))
        WITH ORDINALITY AS t (item, place)
$$;

CREATE FUNCTION merchants.record_json(m merchants.merchant) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', m.id, 'partyId', m.party_id,
        'applicationId', m.application_id, 'kind', merchants.word('KIND', m.kind),
        'askedKind', merchants.word('KIND', m.asked_kind), 'category', m.category,
        'categoryClass', merchants.word('CATEGORY_CLASS', m.category_class),
        'askedCategory', m.asked_category, 'publicName', m.public_name, 'logoRef', m.logo_ref,
        'proposedName', m.proposed_name, 'proposedLogoRef', m.proposed_logo,
        'nameState', merchants.word('NAME_STATE', CASE WHEN m.proposed_name IS NULL
            AND m.public_name IS NOT NULL THEN 'approved' ELSE 'pending' END),
        'flagged', m.flagged, 'feePlan', m.fee_plan,
        'contractRef', COALESCE(m.contract_ref, m.offered_ref),
        'contractVersion', COALESCE(m.contract_version, m.offered_version),
        'contractAcceptedAt', merchants.moment(COALESCE(m.contract_accepted_at, m.offered_at)),
        'settlementTiming', merchants.word('TIMING', m.timing), 'walletId', m.wallet_id,
        'currency', m.currency, 'state', merchants.word('STATE', m.state),
        'reasonCode', m.reason_code, 'firstPaymentAt', merchants.moment(m.first_payment_at),
        'etag', m.etag::text))
$$;
CREATE FUNCTION merchants.shop_json(s merchants.shop) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', s.id, 'merchantId', m.id, 'name', s.name,
        'addressText', s.address_text, 'location', CASE WHEN s.latitude IS NOT NULL THEN
            jsonb_build_object('latitude', s.latitude, 'longitude', s.longitude) END,
        'language', s.language, 'active', s.active))
    FROM merchants.merchant AS m WHERE m.row_id = s.merchant_row
$$;
CREATE FUNCTION merchants.till_json(t merchants.till) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', t.id, 'shopId', s.id, 'number', t.number,
        'active', t.active, 'deviceId', t.device_id, 'sound', t.sound, 'spoken', t.spoken))
    FROM merchants.shop AS s WHERE s.row_id = t.shop_row
$$;
CREATE FUNCTION merchants.access_json(a merchants.person_access, shop merchants.shop,
    m merchants.merchant) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('partyId', a.party_id, 'merchantId', m.id, 'shopId', shop.id,
        'role', merchants.word('ROLE', a.role), 'rights', (SELECT COALESCE(jsonb_agg(
            merchants.word('RIGHT', r)), '[]') FROM unnest(a.rights) AS r),
        'refundLimit', merchants.money(m.currency, a.refund_limit),
        'refundDayLimit', merchants.money(m.currency, a.refund_day_limit), 'active', a.active)
$$;

-- The rights row of a person for a shop, or for the merchant as a whole. Nothing is no.
CREATE FUNCTION merchants.seat(who jsonb, merchant bigint, shop bigint)
RETURNS merchants.person_access
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT a FROM merchants.person_access AS a
    WHERE a.merchant_row = merchant AND a.party_id = who->>'person' AND a.active
        AND (a.role = 'owner' OR (('user' = ANY (merchants.texts(who->'rights'))
            OR a.rights && merchants.texts(who->'rights'))
            AND (shop IS NULL OR a.shop_row = shop)))
    ORDER BY a.role = 'owner' DESC, a.role = 'manager' DESC, a.row_id LIMIT 1
$$;

-- The merchant of the request for somebody who may do this in the shop. A stranger learns nothing.
-- `alone` keeps every other change and sale of the merchant out; otherwise only changes wait.
CREATE FUNCTION merchants.enter(who jsonb, merchant text, shop bigint, alone boolean)
RETURNS merchants.merchant
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant;
BEGIN
    IF alone THEN
        SELECT * INTO m FROM merchants.merchant AS x WHERE x.id = merchant FOR NO KEY UPDATE;
    ELSE
        SELECT * INTO m FROM merchants.merchant AS x WHERE x.id = merchant FOR SHARE;
    END IF;
    IF m.row_id IS NULL OR (NOT who ? 'staff' AND NOT EXISTS (
        SELECT FROM merchants.person_access AS a WHERE a.merchant_row = m.row_id
            AND a.party_id = who->>'person' AND a.active)) THEN
        PERFORM merchants.refuse('MNONE');
    END IF;
    IF NOT who ? 'staff' AND (merchants.seat(who, m.row_id, shop)).row_id IS NULL THEN
        PERFORM merchants.refuse('MDENY');
    END IF;
    RETURN m;
END $$;

CREATE FUNCTION merchants.shop_of(merchant text, shop text) RETURNS merchants.shop
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    s merchants.shop;
BEGIN
    SELECT x.* INTO s FROM merchants.shop AS x
        JOIN merchants.merchant AS m ON m.row_id = x.merchant_row
        WHERE x.id = shop AND m.id = merchant;
    IF s.row_id IS NULL THEN PERFORM merchants.refuse('MNONE'); END IF;
    RETURN s;
END $$;
CREATE FUNCTION merchants.till_of(merchant text, till text) RETURNS merchants.till
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    t merchants.till;
BEGIN
    SELECT x.* INTO t FROM merchants.till AS x
        JOIN merchants.shop AS s ON s.row_id = x.shop_row
        JOIN merchants.merchant AS m ON m.row_id = s.merchant_row
        WHERE x.id = till AND m.id = merchant;
    IF t.row_id IS NULL THEN PERFORM merchants.refuse('MNONE'); END IF;
    RETURN t;
END $$;

-- Which states allow what (MER-085, MER-086).
CREATE FUNCTION merchants.must(m merchants.merchant, need text) RETURNS void
LANGUAGE plpgsql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF m.state = 'closed' OR (need IN ('sell', 'grow') AND m.state NOT IN ('active', 'restricted'))
        THEN PERFORM merchants.refuse('M2105');
    ELSIF need IN ('grow', 'widen') AND m.state = 'restricted' THEN
        PERFORM merchants.refuse('M2111');
    ELSIF need = 'widen' AND m.state = 'suspended' THEN
        PERFORM merchants.refuse('M2105');
    END IF;
END $$;

CREATE FUNCTION merchants.same(m merchants.merchant, request jsonb) RETURNS void
LANGUAGE plpgsql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF m.etag::text IS DISTINCT FROM request->>'etag' THEN PERFORM merchants.refuse('MCHNG'); END IF;
END $$;

CREATE FUNCTION merchants.send(m merchants.merchant, errand text, called text, content jsonb,
    at timestamptz) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO merchants.errand (merchant_row, task, name, what, next_at)
    VALUES (m.row_id, errand, called, content, at) ON CONFLICT (task, name) DO NOTHING
$$;

CREATE FUNCTION merchants.state_event(m merchants.merchant, old text) RETURNS jsonb
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('type', 'statusChanged', 'data', jsonb_build_object(
        'merchantId', m.id, 'oldState', old, 'newState', m.state,
        'reasonCode', COALESCE(m.reason_code, 'done'), 'terms', m.timing))
$$;

-- Moves a merchant as far as what is known allows (MER-002, MER-003, MER-005).
CREATE FUNCTION merchants.progress(merchant bigint) RETURNS merchants.merchant
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant;
BEGIN
    UPDATE merchants.merchant AS x SET kind = x.asked_kind, asked_kind = NULL,
        application_id = x.asked_application, asked_application = NULL, asked_identified = false,
        asked_decided = false, fee_plan = x.asked_kind
    WHERE x.row_id = merchant AND x.asked_decided AND x.asked_identified
        -- The contract of the kind before does not bind the new one.
        AND x.contract_accepted_at >= x.asked_at AND x.public_name IS NOT NULL;
    UPDATE merchants.merchant AS x SET state = 'approved', reason_code = 'approved'
    WHERE x.row_id = merchant AND x.state = 'checking' AND x.identified AND x.decided
        AND (x.kind = 'micro' OR (x.contract_ref IS NOT NULL AND x.public_name IS NOT NULL));
    SELECT * INTO m FROM merchants.merchant AS x WHERE x.row_id = merchant;
    RETURN m;
END $$;

-- A code of a till: the poster, or one payment.
CREATE TABLE merchants.code (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id text NOT NULL UNIQUE CHECK (id ~ '^qrc_[0-9a-z]{26}$'),
    till_row bigint NOT NULL REFERENCES merchants.till,
    kind text NOT NULL CHECK (kind IN ('static', 'dynamic')),
    amount bigint CHECK (amount > 0),
    reference text CHECK (reference ~ '^[A-Za-z0-9_.-]{1,25}$'),
    created_by text,
    created_at timestamptz NOT NULL,
    expires_at timestamptz,
    state text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'paid', 'expired', 'cancelled',
        'void')),
    CHECK ((kind = 'dynamic') = (amount IS NOT NULL) AND (kind = 'dynamic') = (expires_at IS NOT NULL)),
    CHECK (kind = 'dynamic' OR state IN ('open', 'void'))
);
CREATE UNIQUE INDEX code_in_force ON merchants.code (till_row)
    WHERE kind = 'static' AND state = 'open';
CREATE INDEX code_due ON merchants.code (expires_at, row_id)
    WHERE kind = 'dynamic' AND state = 'open';
CREATE FUNCTION merchants.guard_code() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state <> 'open' OR to_jsonb(NEW) - '{state,cause_id}'::text[]
        <> to_jsonb(OLD) - '{state,cause_id}'::text[] THEN
        RAISE EXCEPTION 'a code only ends' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_code BEFORE UPDATE ON merchants.code
    FOR EACH ROW EXECUTE FUNCTION merchants.guard_code();
SELECT kit.keep('merchants.code', 'state');

-- `content` is written by the module from what stands here; the database never keeps it.
CREATE FUNCTION merchants.code_json(c merchants.code) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', c.id, 'tillId', t.id,
        'kind', merchants.word('CODE_KIND', c.kind), 'content', '-',
        'amount', merchants.money(m.currency, c.amount), 'reference', c.reference,
        'expiresAt', merchants.moment(c.expires_at), 'state', merchants.word('CODE_STATE', c.state)))
    FROM merchants.till AS t JOIN merchants.shop AS s ON s.row_id = t.shop_row
        JOIN merchants.merchant AS m ON m.row_id = s.merchant_row WHERE t.row_id = c.till_row
$$;

CREATE FUNCTION merchants.new_till(shop bigint, ids jsonb, sound boolean, spoken boolean,
    at timestamptz) RETURNS merchants.till
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    t merchants.till;
BEGIN
    INSERT INTO merchants.till (id, shop_row, number, sound, spoken)
    VALUES (ids->>'till', shop, ids->>'number', sound, spoken)
    ON CONFLICT (number) DO NOTHING RETURNING * INTO t;
    IF t.row_id IS NULL THEN PERFORM merchants.refuse('MTAKE'); END IF;
    INSERT INTO merchants.code (id, till_row, kind, created_at)
    VALUES (ids->>'code', t.row_id, 'static', at);
    RETURN t;
END $$;

-- The name of nobody else: equal is refused, similar is shown to staff (MER-021).
CREATE FUNCTION merchants.name_check(own bigint, given jsonb) RETURNS boolean
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (given->>'reserved')::boolean OR EXISTS (SELECT FROM merchants.merchant AS x
        WHERE x.name_fold = given->>'fold' AND x.state <> 'closed'
            AND x.row_id IS DISTINCT FROM own) OR EXISTS (SELECT FROM merchants.merchant AS x
        WHERE x.proposed_fold = given->>'fold' AND x.state <> 'closed'
            AND x.row_id IS DISTINCT FROM own) THEN
        PERFORM merchants.refuse('M2104');
    END IF;
    RETURN (given->>'similar')::boolean OR EXISTS (SELECT FROM merchants.merchant AS x
        WHERE x.name_keys && merchants.texts(given->'keys') AND x.state <> 'closed'
            AND x.row_id IS DISTINCT FROM own);
END $$;

CREATE FUNCTION merchants.apply(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant;
    s merchants.shop;
    at timestamptz := (who->>'at')::timestamptz;
    flag boolean := merchants.name_check(NULL, given->'name');
    small boolean := request->>'kind' = 'MERCHANT_KIND_MICRO';
BEGIN
    INSERT INTO merchants.merchant (id, party_id, application_id, kind, category, category_class,
        currency, language, proposed_name, proposed_logo, proposed_fold, proposed_keys, flagged,
        fee_plan, timing, timing_after, state, reason_code, created_at)
    VALUES (given->'ids'->>'merchant', who->>'party', request->>'applicationId',
        merchants.plain('KIND', request->>'kind'), request->>'category', given->>'class',
        request->>'currency', request->>'language', request->>'publicName',
        (request->>'logoRef')::uuid, given->'name'->>'fold',
        merchants.texts(given->'name'->'keys'), flag,
        merchants.plain('KIND', request->>'kind'), 'delayed', given->>'timing', 'applied',
        'applied', at)
    ON CONFLICT DO NOTHING RETURNING * INTO m;
    IF m.row_id IS NULL THEN PERFORM merchants.refuse('M2100'); END IF;
    INSERT INTO merchants.shop (id, merchant_row, name, address_text, latitude, longitude, language)
    VALUES (given->'ids'->>'shop', m.row_id, request->>'shopName', request->>'addressText',
        request->'location'->>'latitude', request->'location'->>'longitude', request->>'language')
    RETURNING * INTO s;
    PERFORM merchants.new_till(s.row_id, given->'ids', true, false, at);
    INSERT INTO merchants.person_access (merchant_row, party_id, role, rights, refund_limit,
        refund_day_limit)
    VALUES (m.row_id, who->>'person', 'owner', '{sell,refund,report,manage}',
        9223372036854775807, 9223372036854775807);
    IF small THEN
        UPDATE merchants.merchant AS x SET state = 'checking', reason_code = 'identified',
            identified = true, decided = m.category_class = 'allowed'
                AND NOT (given->>'review')::boolean AND NOT flag
        WHERE x.row_id = m.row_id RETURNING * INTO m;
    END IF;
    IF flag OR NOT small OR NOT m.decided THEN
        PERFORM merchants.send(m, 'review', m.id, jsonb_build_object('merchantId', m.id,
            'reason', CASE WHEN flag THEN 'name' ELSE 'application' END), at);
    END IF;
    m := merchants.progress(m.row_id);
    RETURN QUERY SELECT jsonb_build_object('merchant', merchants.record_json(m)), '[]'::jsonb;
END $$;

-- `onboarding` has ended an application (MER-001, MER-003). The same news again changes nothing.
CREATE FUNCTION merchants.identified(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant;
    old text;
    good boolean := (request->>'completed')::boolean;
    app text := request->>'applicationId';
BEGIN
    SELECT * INTO m FROM merchants.merchant AS x
        WHERE (x.application_id = app OR x.asked_application = app) FOR NO KEY UPDATE;
    IF m.row_id IS NULL OR m.state = 'closed' THEN RETURN; END IF;
    old := m.state;
    IF m.asked_application = app THEN
        IF good THEN
            UPDATE merchants.merchant AS x SET asked_identified = true WHERE x.row_id = m.row_id;
        ELSE
            UPDATE merchants.merchant AS x SET asked_kind = NULL, asked_application = NULL,
                asked_identified = false, asked_decided = false WHERE x.row_id = m.row_id;
        END IF;
    ELSIF good AND m.state = 'applied' THEN
        UPDATE merchants.merchant AS x SET state = 'checking', identified = true,
            reason_code = 'identified' WHERE x.row_id = m.row_id;
    ELSIF NOT good AND m.state IN ('applied', 'checking') THEN
        UPDATE merchants.merchant AS x SET state = 'closed', reason_code = 'identification_failed'
            WHERE x.row_id = m.row_id;
    ELSE
        RETURN;
    END IF;
    m := merchants.progress(m.row_id);
    RETURN QUERY SELECT jsonb_build_object('merchantId', m.id), CASE WHEN m.state <> old THEN
        jsonb_build_array(merchants.state_event(m, old)) ELSE '[]' END;
END $$;

-- The wallet is open: the merchant is active and is told of (MER-005).
CREATE FUNCTION merchants.activate(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant;
BEGIN
    UPDATE merchants.merchant AS x SET wallet_id = given->>'wallet', state = 'active',
        reason_code = 'approved'
    WHERE x.id = request->>'merchantId' AND x.state = 'approved' RETURNING * INTO m;
    IF m.row_id IS NULL THEN RETURN; END IF;
    RETURN QUERY SELECT jsonb_build_object('merchantId', m.id), jsonb_build_array(
        jsonb_build_object('type', 'registered', 'data', jsonb_build_object('merchantId', m.id,
            'kind', m.kind, 'category', m.category, 'settlementTerms', m.timing)),
        merchants.state_event(m, 'approved'));
END $$;

CREATE FUNCTION merchants.upgrade(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.enter(who, request->>'merchantId', NULL, true);
    wished text := merchants.plain('KIND', request->>'kind');
BEGIN
    PERFORM merchants.same(m, request);
    PERFORM merchants.must(m, 'widen');
    IF wished = 'micro' OR wished = m.kind OR m.kind = 'company' OR m.asked_kind IS NOT NULL
        OR EXISTS (SELECT FROM merchants.merchant AS x
            WHERE x.application_id = request->>'applicationId') THEN
        PERFORM merchants.refuse('MF002');
    END IF;
    UPDATE merchants.merchant AS x SET asked_kind = wished, asked_at = (who->>'at')::timestamptz,
        asked_application = request->>'applicationId'
    WHERE x.row_id = m.row_id RETURNING * INTO m;
    PERFORM merchants.send(m, 'review', request->>'applicationId',
        jsonb_build_object('merchantId', m.id, 'reason', 'upgrade'), (who->>'at')::timestamptz);
    RETURN QUERY SELECT jsonb_build_object('merchant', merchants.record_json(m)), '[]'::jsonb;
END $$;

CREATE FUNCTION merchants.accept_contract(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.enter(who, request->>'merchantId', NULL, true);
BEGIN
    PERFORM merchants.same(m, request);
    PERFORM merchants.must(m, 'keep');
    IF request->>'version' <> given->>'contract' THEN PERFORM merchants.refuse('MF003'); END IF;
    UPDATE merchants.merchant AS x SET offered_ref = (request->>'documentRef')::uuid,
        offered_version = request->>'version', offered_at = (who->>'at')::timestamptz
    WHERE x.row_id = m.row_id RETURNING * INTO m;
    PERFORM merchants.send(m, 'review', request->>'documentRef',
        jsonb_build_object('merchantId', m.id, 'reason', 'contract'), (who->>'at')::timestamptz);
    RETURN QUERY SELECT jsonb_build_object('merchant', merchants.record_json(m)), '[]'::jsonb;
END $$;

CREATE FUNCTION merchants.approve_contract(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.enter(who, request->>'merchantId', NULL, true);
    old text := m.state;
BEGIN
    PERFORM merchants.same(m, request);
    IF m.state = 'closed' OR m.offered_ref IS NULL THEN PERFORM merchants.refuse('MCHNG'); END IF;
    UPDATE merchants.merchant AS x SET contract_ref = x.offered_ref,
        contract_version = x.offered_version, contract_accepted_at = x.offered_at,
        contract_approved_by = merchants.texts(who->'staff'), offered_ref = NULL,
        offered_version = NULL, offered_at = NULL
    WHERE x.row_id = m.row_id;
    m := merchants.progress(m.row_id);
    RETURN QUERY SELECT jsonb_build_object('merchant', merchants.record_json(m)),
        CASE WHEN m.state <> old THEN jsonb_build_array(merchants.state_event(m, old))
            ELSE '[]' END;
END $$;

-- One decision about what waits: the application, then a larger kind, then a new category
-- (MER-003, MER-004, MER-006).
CREATE FUNCTION merchants.decide_application(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.enter(who, request->>'merchantId', NULL, true);
    old text := m.state;
    yes boolean := request->>'decision' = 'MERCHANT_DECISION_APPROVE';
    papers uuid[] := merchants.texts(request->'evidence')::uuid[];
    listed integer := (given->'papers'->>COALESCE(CASE WHEN m.decided THEN m.asked_category END,
        m.category))::integer;
    worse boolean;
BEGIN
    PERFORM merchants.same(m, request);
    IF m.state = 'checking' AND NOT m.decided THEN
        IF yes AND cardinality(papers || m.evidence) < COALESCE(listed, 2147483647) THEN
            PERFORM merchants.refuse('MF004');
        END IF;
        UPDATE merchants.merchant AS x SET decided = yes, evidence = x.evidence || papers,
            decided_by = merchants.texts(who->'staff'), reason_code = request->>'reasonCode',
            state = CASE WHEN yes THEN x.state ELSE 'closed' END WHERE x.row_id = m.row_id;
    ELSIF m.asked_kind IS NOT NULL AND NOT m.asked_decided THEN
        UPDATE merchants.merchant AS x SET asked_decided = yes,
            asked_kind = CASE WHEN yes THEN x.asked_kind END,
            asked_application = CASE WHEN yes THEN x.asked_application END,
            asked_identified = yes AND x.asked_identified WHERE x.row_id = m.row_id;
    ELSIF m.asked_category IS NOT NULL THEN
        IF yes AND cardinality(papers || m.asked_evidence) < COALESCE(listed, 2147483647) THEN
            PERFORM merchants.refuse('MF004');
        END IF;
        worse := yes AND m.asked_class = 'restricted' AND m.category_class = 'allowed';
        UPDATE merchants.merchant AS x SET category = CASE WHEN yes THEN x.asked_category
                ELSE x.category END,
            category_class = CASE WHEN yes THEN x.asked_class ELSE x.category_class END,
            decided_by = CASE WHEN yes THEN merchants.texts(who->'staff') ELSE x.decided_by END,
            evidence = CASE WHEN yes THEN x.asked_evidence || papers ELSE x.evidence END,
            asked_category = NULL, asked_class = NULL, asked_evidence = '{}',
            reason_code = CASE WHEN worse THEN 'category' ELSE x.reason_code END,
            state = CASE WHEN worse AND x.state = 'active' THEN 'restricted' ELSE x.state END
        WHERE x.row_id = m.row_id;
        IF worse THEN
            PERFORM merchants.send(m, 'risk_case', m.id || '/category/' || m.asked_category,
                jsonb_build_object('merchantId', m.id, 'reason', 'category'),
                (who->>'at')::timestamptz);
        END IF;
    ELSE
        PERFORM merchants.refuse('MCHNG');
    END IF;
    m := merchants.progress(m.row_id);
    RETURN QUERY SELECT jsonb_build_object('merchant', merchants.record_json(m)),
        CASE WHEN m.state <> old THEN jsonb_build_array(merchants.state_event(m, old))
            ELSE '[]' END;
END $$;

CREATE FUNCTION merchants.approve_name(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.enter(who, request->>'merchantId', NULL, true);
    old text := m.state;
    yes boolean := request->>'decision' = 'MERCHANT_DECISION_APPROVE';
BEGIN
    PERFORM merchants.same(m, request);
    IF m.state = 'closed' OR m.proposed_name IS NULL THEN PERFORM merchants.refuse('MCHNG'); END IF;
    BEGIN
        UPDATE merchants.merchant AS x SET
            public_name = CASE WHEN yes THEN x.proposed_name ELSE x.public_name END,
            logo_ref = CASE WHEN yes THEN x.proposed_logo ELSE x.logo_ref END,
            name_fold = CASE WHEN yes THEN x.proposed_fold ELSE x.name_fold END,
            name_keys = CASE WHEN yes THEN x.proposed_keys ELSE x.name_keys END,
            name_approved_by = CASE WHEN yes THEN merchants.texts(who->'staff')
                ELSE x.name_approved_by END,
            proposed_name = NULL, proposed_logo = NULL, proposed_fold = NULL, proposed_keys = '{}',
            flagged = false
        WHERE x.row_id = m.row_id;
    EXCEPTION WHEN unique_violation THEN
        PERFORM merchants.refuse('M2104');
    END;
    m := merchants.progress(m.row_id);
    RETURN QUERY SELECT jsonb_build_object('merchant', merchants.record_json(m)),
        CASE WHEN m.state <> old THEN jsonb_build_array(merchants.state_event(m, old))
            ELSE '[]' END;
END $$;

CREATE FUNCTION merchants.change_name(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.enter(who, request->>'merchantId', NULL, true);
    flag boolean;
BEGIN
    PERFORM merchants.same(m, request);
    PERFORM merchants.must(m, 'keep');
    flag := merchants.name_check(m.row_id, given->'name');
    UPDATE merchants.merchant AS x SET proposed_name = request->>'publicName',
        proposed_logo = (request->>'logoRef')::uuid, proposed_fold = given->'name'->>'fold',
        proposed_keys = merchants.texts(given->'name'->'keys'), flagged = flag
    WHERE x.row_id = m.row_id RETURNING * INTO m;
    PERFORM merchants.send(m, 'review', m.id || '/name/' || m.etag, jsonb_build_object(
        'merchantId', m.id, 'reason', 'name'), (who->>'at')::timestamptz);
    RETURN QUERY SELECT jsonb_build_object('merchant', merchants.record_json(m)), '[]'::jsonb;
END $$;

CREATE FUNCTION merchants.change_category(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.enter(who, request->>'merchantId', NULL, true);
BEGIN
    PERFORM merchants.same(m, request);
    PERFORM merchants.must(m, 'keep');
    IF m.state NOT IN ('active', 'restricted') OR m.category = request->>'category' THEN
        PERFORM merchants.refuse('MF005');
    END IF;
    UPDATE merchants.merchant AS x SET asked_category = request->>'category',
        asked_class = given->>'class', asked_evidence = merchants.texts(request->'evidence')::uuid[]
    WHERE x.row_id = m.row_id RETURNING * INTO m;
    PERFORM merchants.send(m, 'review', m.id || '/category/' || m.etag, jsonb_build_object(
        'merchantId', m.id, 'reason', 'category'), (who->>'at')::timestamptz);
    RETURN QUERY SELECT jsonb_build_object('merchant', merchants.record_json(m)), '[]'::jsonb;
END $$;

CREATE FUNCTION merchants.add_shop(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant := merchants.enter(who, request->>'merchantId', NULL, true);
    s merchants.shop;
BEGIN
    PERFORM merchants.must(m, 'widen');
    IF (SELECT count(*) FROM merchants.shop AS x WHERE x.merchant_row = m.row_id)
        >= (given->>'shopsMax')::integer THEN PERFORM merchants.refuse('M2102'); END IF;
    INSERT INTO merchants.shop (id, merchant_row, name, address_text, latitude, longitude, language)
    VALUES (given->'ids'->>'shop', m.row_id, request->>'name', request->>'addressText',
        request->'location'->>'latitude', request->'location'->>'longitude', request->>'language')
    RETURNING * INTO s;
    RETURN QUERY SELECT jsonb_build_object('shop', merchants.shop_json(s)), '[]'::jsonb;
END $$;

CREATE FUNCTION merchants.add_till(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    s merchants.shop := merchants.shop_of(request->>'merchantId', request->>'shopId');
    m merchants.merchant := merchants.enter(who, request->>'merchantId', s.row_id, true);
    t merchants.till;
    c merchants.code;
BEGIN
    PERFORM merchants.must(m, 'widen');
    IF NOT s.active THEN PERFORM merchants.refuse('MF006'); END IF;
    IF (SELECT count(*) FROM merchants.till AS x WHERE x.shop_row = s.row_id)
        >= (given->>'tillsMax')::integer THEN PERFORM merchants.refuse('M2102'); END IF;
    t := merchants.new_till(s.row_id, given->'ids', COALESCE((request->>'sound')::boolean, false),
        COALESCE((request->>'spoken')::boolean, false), (who->>'at')::timestamptz);
    SELECT * INTO c FROM merchants.code AS x WHERE x.till_row = t.row_id AND x.state = 'open'
        AND x.kind = 'static';
    RETURN QUERY SELECT jsonb_build_object('till', merchants.till_json(t),
        'code', merchants.code_json(c)), '[]'::jsonb;
END $$;

CREATE FUNCTION merchants.update_shop(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    s merchants.shop := merchants.shop_of(request->>'merchantId', request->>'shopId');
    m merchants.merchant := merchants.enter(who, request->>'merchantId', s.row_id, true);
BEGIN
    PERFORM merchants.must(m, 'keep');
    UPDATE merchants.shop AS x SET name = COALESCE(request->>'name', x.name),
        address_text = COALESCE(request->>'addressText', x.address_text),
        language = COALESCE(request->>'language', x.language),
        active = COALESCE((request->>'active')::boolean, x.active)
    WHERE x.row_id = s.row_id RETURNING * INTO s;
    RETURN QUERY SELECT jsonb_build_object('shop', merchants.shop_json(s)), '[]'::jsonb;
END $$;

CREATE FUNCTION merchants.update_till(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    t merchants.till := merchants.till_of(request->>'merchantId', request->>'tillId');
    m merchants.merchant := merchants.enter(who, request->>'merchantId', t.shop_row, true);
    off boolean := COALESCE((request->>'unbindDevice')::boolean, false);
BEGIN
    PERFORM merchants.must(m, 'keep');
    IF off AND request ? 'deviceId' THEN PERFORM merchants.refuse('MF007'); END IF;
    BEGIN
        UPDATE merchants.till AS x SET active = COALESCE((request->>'active')::boolean, x.active),
            device_id = CASE WHEN off THEN NULL ELSE COALESCE(request->>'deviceId', x.device_id) END,
            sound = COALESCE((request->>'sound')::boolean, x.sound),
            spoken = COALESCE((request->>'spoken')::boolean, x.spoken)
        WHERE x.row_id = t.row_id RETURNING * INTO t;
    EXCEPTION WHEN unique_violation THEN
        PERFORM merchants.refuse('MF007');
    END;
    IF NOT t.active THEN
        UPDATE merchants.shift AS x SET closed_at = (who->>'at')::timestamptz
        WHERE x.till_row = t.row_id AND x.closed_at IS NULL;
    END IF;
    RETURN QUERY SELECT jsonb_build_object('till', merchants.till_json(t)), '[]'::jsonb;
END $$;

-- What a giver may give: nobody but the owner makes managers, and nobody gives a right or a limit
-- that is not the giver's own, or changes the own row (MER-011).
CREATE FUNCTION merchants.may_give(giver merchants.person_access, wished text, named text[],
    most bigint, day_most bigint, person text) RETURNS void
LANGUAGE plpgsql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF wished = 'owner' OR person = giver.party_id OR (giver.role <> 'owner' AND (
        wished <> 'cashier' OR NOT named <@ giver.rights OR most > giver.refund_limit
        OR day_most > giver.refund_day_limit)) THEN
        PERFORM merchants.refuse('MDENY');
    ELSIF (wished = 'cashier' AND 'manage' = ANY (named)) OR cardinality(named) = 0 THEN
        PERFORM merchants.refuse('MF008');
    END IF;
END $$;

-- `AddCashier` and `UpdateAccess`: the second needs a row that is there.
CREATE FUNCTION merchants.give_access(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    s merchants.shop := merchants.shop_of(request->>'merchantId', request->>'shopId');
    m merchants.merchant := merchants.enter(who, request->>'merchantId', s.row_id, true);
    giver merchants.person_access := merchants.seat(who, m.row_id, s.row_id);
    a merchants.person_access;
    wished text := merchants.plain('ROLE', request->>'role');
    named text[] := (SELECT COALESCE(array_agg(DISTINCT merchants.plain('RIGHT', r)), '{}')
        FROM unnest(merchants.texts(request->'rights')) AS r);
    most bigint := merchants.minor(m.currency, request->'refundLimit');
    day_most bigint := merchants.minor(m.currency, request->'refundDayLimit');
    fresh boolean := (given->>'fresh')::boolean;
BEGIN
    PERFORM merchants.must(m, 'keep');
    PERFORM merchants.may_give(giver, wished, named, most, day_most, request->>'partyId');
    SELECT * INTO a FROM merchants.person_access AS x WHERE x.merchant_row = m.row_id
        AND x.party_id = request->>'partyId' AND x.active
        AND (x.shop_row = s.row_id OR x.role = 'owner') ORDER BY x.role = 'owner' DESC LIMIT 1;
    IF a.role = 'owner' OR (giver.role <> 'owner' AND a.role = 'manager') THEN
        PERFORM merchants.refuse('MDENY');
    ELSIF fresh = (a.row_id IS NOT NULL) THEN
        PERFORM merchants.refuse(CASE WHEN fresh THEN 'MF009' ELSE 'MNONE' END);
    END IF;
    IF fresh THEN
        INSERT INTO merchants.person_access (merchant_row, shop_row, party_id, role, rights,
            refund_limit, refund_day_limit)
        VALUES (m.row_id, s.row_id, request->>'partyId', wished, named, most, day_most)
        RETURNING * INTO a;
        PERFORM merchants.send(m, 'relation', a.row_id || '/on', jsonb_build_object('partyId',
            a.party_id, 'shopId', s.id), (who->>'at')::timestamptz);
    ELSE
        UPDATE merchants.person_access AS x SET role = wished, rights = named, refund_limit = most,
            refund_day_limit = day_most WHERE x.row_id = a.row_id RETURNING * INTO a;
    END IF;
    RETURN QUERY SELECT jsonb_build_object('access', merchants.access_json(a, s, m)), '[]'::jsonb;
END $$;

-- Ends rights, shifts and the relation (MER-015). Used by the operation and by news of `parties`.
CREATE FUNCTION merchants.end_access(a merchants.person_access, at timestamptz) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m merchants.merchant;
BEGIN
    UPDATE merchants.person_access AS x SET active = false WHERE x.row_id = a.row_id AND x.active;
    UPDATE merchants.shift AS x SET closed_at = at FROM merchants.till AS t
    WHERE t.row_id = x.till_row AND t.shop_row = a.shop_row AND x.party_id = a.party_id
        AND x.closed_at IS NULL;
    SELECT * INTO m FROM merchants.merchant AS x WHERE x.row_id = a.merchant_row;
    PERFORM merchants.send(m, 'relation', a.row_id || '/off', jsonb_build_object('partyId', a.party_id,
        'shopId', (SELECT s.id FROM merchants.shop AS s WHERE s.row_id = a.shop_row)), at);
END $$;

CREATE FUNCTION merchants.remove_access(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    s merchants.shop := merchants.shop_of(request->>'merchantId', request->>'shopId');
    m merchants.merchant := merchants.enter(who, request->>'merchantId', s.row_id, true);
    giver merchants.person_access := merchants.seat(who, m.row_id, s.row_id);
    a merchants.person_access;
BEGIN
    SELECT * INTO a FROM merchants.person_access AS x WHERE x.shop_row = s.row_id
        AND x.party_id = request->>'partyId' AND x.active;
    IF a.row_id IS NULL THEN PERFORM merchants.refuse('MNONE');
    ELSIF giver.role <> 'owner' AND a.role = 'manager' THEN PERFORM merchants.refuse('MDENY');
    END IF;
    PERFORM merchants.end_access(a, (who->>'at')::timestamptz);
    a.active := false;
    RETURN QUERY SELECT jsonb_build_object('access', merchants.access_json(a, s, m)), '[]'::jsonb;
END $$;

-- A relation ended or a device was removed elsewhere (MER-015).
CREATE FUNCTION merchants.person_left(who jsonb, request jsonb, given jsonb)
RETURNS TABLE (answer jsonb, events jsonb)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    a merchants.person_access;
    at timestamptz := (who->>'at')::timestamptz;
BEGIN
    FOR a IN SELECT x.* FROM merchants.person_access AS x
        JOIN merchants.shop AS s ON s.row_id = x.shop_row
        WHERE x.party_id = request->>'partyId' AND x.active
            AND (NOT request ? 'shopId' OR s.id = request->>'shopId')
        ORDER BY x.row_id FOR UPDATE OF x LOOP
        PERFORM merchants.end_access(a, at);
    END LOOP;
    UPDATE merchants.shift AS x SET closed_at = at FROM merchants.till AS t
        WHERE t.row_id = x.till_row AND t.device_id = request->>'deviceId' AND x.closed_at IS NULL;
    UPDATE merchants.till AS x SET device_id = NULL WHERE x.device_id = request->>'deviceId';
    RETURN QUERY SELECT '{}'::jsonb, '[]'::jsonb;
END $$;
