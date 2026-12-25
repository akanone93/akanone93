-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Using and expiring points (MKT-081 to MKT-085), coupons (MKT-090 to MKT-093) and marketing
-- once per person (MKT-076).

CREATE TABLE market.redemption (
    movement_id text PRIMARY KEY CHECK (movement_id ~ '^mov_[0-9a-hjkmnp-tv-z]{26}$'),
    caller text NOT NULL CHECK (length(caller) BETWEEN 1 AND 200),
    request_key text NOT NULL CHECK (request_key ~ '^[0-9a-f-]{36}$'),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    points bigint NOT NULL CHECK (points > 0),
    points_currency text NOT NULL CHECK (points_currency ~ '^XP[A-Z]$'),
    value bigint NOT NULL CHECK (value > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    state text NOT NULL CHECK (state IN ('asked', 'done', 'refused')),
    cause_id uuid NOT NULL,
    UNIQUE (caller, request_key)
);
CREATE INDEX redemption_party ON market.redemption (party_id);
SELECT kit.keep('market.redemption', 'state');
REVOKE INSERT, UPDATE ON market.redemption FROM market_write;

CREATE TABLE market.redemption_lot (
    movement_id text NOT NULL REFERENCES market.redemption (movement_id),
    lot_id text NOT NULL REFERENCES market.points_lot (id),
    points bigint NOT NULL CHECK (points > 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (movement_id, lot_id)
);
SELECT kit.keep('market.redemption_lot', 'history');
REVOKE INSERT ON market.redemption_lot FROM market_write;

-- Holds the points before `movement` is asked (MKT-083). Answers NEW, ASKED, DONE, REFUSED,
-- KEY_REUSED or NOT_ENOUGH.
CREATE FUNCTION market.redeem_points(
    p_movement text, p_party text, p_caller text, p_key text, p_points bigint, p_min bigint,
    p_points_currency text, p_value bigint, p_currency text,
    OUT outcome text, OUT movement text, OUT value bigint, OUT currency text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    had market.redemption;
    lot market.points_lot;
    open_points bigint;
    owed bigint;
    rest bigint := p_points;
    part bigint;
BEGIN
    PERFORM pg_advisory_xact_lock(7386, hashtext(p_party));
    SELECT r.* INTO had FROM market.redemption AS r
    WHERE r.caller = p_caller AND r.request_key = p_key;
    IF had.movement_id IS NOT NULL THEN
        movement := had.movement_id;
        value := had.value;
        currency := had.currency;
        outcome := CASE WHEN had.party_id <> p_party OR had.points <> p_points THEN 'KEY_REUSED'
            ELSE upper(had.state) END;
        RETURN;
    END IF;
    SELECT coalesce(sum(l.remaining), 0) INTO open_points FROM market.points_lot AS l
    WHERE l.party_id = p_party AND l.state = 'open' AND l.currency = p_points_currency
        AND l.expires_at > transaction_timestamp();
    SELECT coalesce((SELECT a.debt FROM market.points_account AS a
        WHERE a.party_id = p_party), 0) INTO owed;
    IF p_points < p_min OR p_points > open_points - owed OR p_value <= 0 THEN
        outcome := 'NOT_ENOUGH';
        RETURN;
    END IF;
    INSERT INTO market.redemption (movement_id, caller, request_key, party_id, points,
        points_currency, value, currency, state)
    VALUES (p_movement, p_caller, p_key, p_party, p_points, p_points_currency, p_value,
        p_currency, 'asked');
    FOR lot IN SELECT l.* FROM market.points_lot AS l
        WHERE l.party_id = p_party AND l.state = 'open' AND l.currency = p_points_currency
            AND l.expires_at > transaction_timestamp()
        ORDER BY l.expires_at, l.id FOR UPDATE
    LOOP
        EXIT WHEN rest = 0;
        part := least(lot.remaining, rest);
        UPDATE market.points_lot AS l SET remaining = l.remaining - part,
            state = CASE WHEN l.remaining = part THEN 'used' ELSE 'open' END
        WHERE l.id = lot.id;
        INSERT INTO market.redemption_lot (movement_id, lot_id, points)
        VALUES (p_movement, lot.id, part);
        rest := rest - part;
    END LOOP;
    INSERT INTO market.points_entry (party_id, kind, points)
    VALUES (p_party, 'redeemed', p_points);
    movement := p_movement;
    value := p_value;
    currency := p_currency;
    outcome := 'NEW';
END;
$$;

-- The known end of a redemption. A refused one puts the points back, less what is owed.
CREATE FUNCTION market.finish_redemption(p_movement text, p_done boolean, p_take text)
RETURNS TABLE (party text, points bigint)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    had market.redemption;
    owed bigint;
BEGIN
    IF p_done IS NULL THEN
        RAISE EXCEPTION 'an unknown answer decides nothing' USING ERRCODE = 'WC003';
    END IF;
    SELECT r.* INTO had FROM market.redemption AS r WHERE r.movement_id = p_movement;
    IF had.movement_id IS NULL THEN
        RETURN;
    END IF;
    PERFORM pg_advisory_xact_lock(7386, hashtext(had.party_id));
    SELECT r.* INTO had FROM market.redemption AS r WHERE r.movement_id = p_movement FOR UPDATE;
    IF had.state <> 'asked' THEN
        RETURN;
    END IF;
    UPDATE market.redemption AS r SET state = CASE WHEN p_done THEN 'done' ELSE 'refused' END
    WHERE r.movement_id = p_movement;
    IF NOT p_done THEN
        UPDATE market.points_lot AS l SET remaining = l.remaining + u.points, state = 'open'
        FROM market.redemption_lot AS u
        WHERE u.movement_id = p_movement AND l.id = u.lot_id;
        INSERT INTO market.points_entry (party_id, kind, points)
        VALUES (had.party_id, 'restored', had.points);
        SELECT least(a.debt, had.points) INTO owed FROM market.points_account AS a
        WHERE a.party_id = had.party_id;
        IF owed > 0 THEN
            PERFORM market.take_points(had.party_id, had.points_currency, owed, p_take);
            UPDATE market.points_account AS a SET debt = a.debt - owed
            WHERE a.party_id = had.party_id;
        END IF;
    END IF;
    party := had.party_id;
    points := had.points;
    RETURN NEXT;
END;
$$;

-- Lots past their end, one for each ID given (MKT-081).
CREATE FUNCTION market.expire_points(p_movements text[]) RETURNS bigint
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    lot market.points_lot;
    done integer := 0;
BEGIN
    FOR lot IN SELECT l.* FROM market.points_lot AS l
        WHERE l.state = 'open' AND l.expires_at <= transaction_timestamp()
        ORDER BY l.party_id, l.id LIMIT cardinality(p_movements)
    LOOP
        PERFORM pg_advisory_xact_lock(7386, hashtext(lot.party_id));
        SELECT l.* INTO lot FROM market.points_lot AS l WHERE l.id = lot.id FOR UPDATE;
        CONTINUE WHEN lot.state <> 'open';
        done := done + 1;
        UPDATE market.points_lot AS l SET remaining = 0, state = 'expired' WHERE l.id = lot.id;
        INSERT INTO market.points_take (movement_id, party_id, currency, points, state)
        VALUES (p_movements[done], lot.party_id, lot.currency, lot.remaining, 'asked');
        INSERT INTO market.points_entry (party_id, kind, points)
        VALUES (lot.party_id, 'expired', lot.remaining);
    END LOOP;
    RETURN done;
END;
$$;

-- Marks the lots that end within the notice time, once, and sums them by person and day.
CREATE FUNCTION market.notice_expiring(p_days integer, p_limit bigint)
RETURNS TABLE (party text, points bigint, day text)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS (
        SELECT l.id FROM market.points_lot AS l
        WHERE l.state = 'open' AND NOT l.noticed
            AND l.expires_at <= transaction_timestamp() + make_interval(days => p_days)
        ORDER BY l.id LIMIT p_limit FOR UPDATE
    ), marked AS (
        UPDATE market.points_lot AS l SET noticed = true FROM due WHERE l.id = due.id
        RETURNING l.party_id, l.remaining, l.expires_at
    )
    SELECT m.party_id, sum(m.remaining)::bigint,
        to_char(m.expires_at AT TIME ZONE 'UTC', 'YYYY-MM-DD')
    FROM marked AS m GROUP BY 1, 3 ORDER BY 1, 3;
$$;

-- The coupon terms of an offer whose benefit is a coupon.
ALTER TABLE market.offer
    ADD COLUMN coupon_kind text CHECK (coupon_kind IN ('single', 'common')),
    ADD COLUMN coupon_uses integer CHECK (coupon_uses > 0),
    ADD COLUMN coupon_per_person integer CHECK (coupon_per_person > 0),
    ADD COLUMN coupon_from timestamptz,
    ADD COLUMN coupon_to timestamptz,
    ADD COLUMN borne_by text CHECK (borne_by IN ('partner', 'institution')),
    ADD CONSTRAINT offer_borne CHECK (borne_by IS DISTINCT FROM 'partner'
        OR partner_id IS NOT NULL);

-- A code is kept only as a keyed hash (MKT-091).
CREATE TABLE market.coupon (
    code_hash text PRIMARY KEY CHECK (code_hash ~ '^[0-9a-f]{64}$'),
    offer_id text NOT NULL REFERENCES market.offer (id),
    kind text NOT NULL CHECK (kind IN ('single', 'common')),
    party_id text CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    source_movement text CHECK (source_movement ~ '^mov_[0-9a-hjkmnp-tv-z]{26}$'),
    uses_total integer NOT NULL CHECK (uses_total > 0),
    uses_left integer NOT NULL,
    cause_id uuid NOT NULL,
    UNIQUE (offer_id, source_movement),
    CONSTRAINT coupon_left CHECK (uses_left BETWEEN 0 AND uses_total),
    CONSTRAINT coupon_single CHECK (kind <> 'single'
        OR (party_id IS NOT NULL AND source_movement IS NOT NULL AND uses_total = 1))
);
CREATE INDEX coupon_owner ON market.coupon (offer_id, party_id);
SELECT kit.keep('market.coupon', 'state');
REVOKE INSERT, UPDATE ON market.coupon FROM market_write;

CREATE TABLE market.coupon_failure (
    seq bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
CREATE INDEX coupon_failure_party ON market.coupon_failure (party_id, at);
SELECT kit.keep('market.coupon_failure', 'history');
REVOKE INSERT ON market.coupon_failure FROM market_write;

CREATE TABLE market.coupon_use (
    request_id text PRIMARY KEY REFERENCES market.payment_request (id),
    code_hash text NOT NULL REFERENCES market.coupon (code_hash),
    offer_id text NOT NULL REFERENCES market.offer (id),
    party_id text NOT NULL,
    discount bigint NOT NULL CHECK (discount > 0),
    state text NOT NULL CHECK (state IN ('reserved', 'confirmed', 'freed')),
    cause_id uuid NOT NULL
);
CREATE INDEX coupon_use_person ON market.coupon_use (offer_id, party_id);
CREATE INDEX coupon_use_code ON market.coupon_use (code_hash, party_id);
SELECT kit.keep('market.coupon_use', 'state');
REVOKE INSERT, UPDATE ON market.coupon_use FROM market_write;

ALTER TABLE market.payment_request
    ADD COLUMN discount bigint NOT NULL DEFAULT 0,
    ADD COLUMN coupon_hash text REFERENCES market.coupon (code_hash),
    ADD CONSTRAINT request_discount CHECK (discount >= 0 AND discount < amount
        AND (discount = 0) = (coupon_hash IS NULL)),
    ADD CONSTRAINT request_refunded_paid CHECK (refunded <= amount - discount);

-- What a code takes off this payment: OK, INVALID (the reason is not told, MKT-092) or
-- NOT_AVAILABLE (the offer is stopped or its budget is used up).
CREATE FUNCTION market.coupon_worth(p_hash text, p_party text, p_partner text,
    p_amount bigint, p_currency text, OUT outcome text, OUT discount bigint)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    c market.coupon;
    o market.offer;
    mine_count bigint;
    mine_sum bigint;
    code_count bigint;
BEGIN
    outcome := 'INVALID';
    SELECT x.* INTO c FROM market.coupon AS x WHERE x.code_hash = p_hash;
    IF c.code_hash IS NULL THEN
        RETURN;
    END IF;
    SELECT f.* INTO o FROM market.offer AS f WHERE f.id = c.offer_id;
    SELECT count(*), coalesce(sum(u.discount), 0),
        count(*) FILTER (WHERE u.code_hash = p_hash)
    INTO mine_count, mine_sum, code_count FROM market.coupon_use AS u
    WHERE u.offer_id = o.id AND u.party_id = p_party AND u.state <> 'freed';
    IF (c.kind = 'single' AND c.party_id <> p_party) OR c.uses_left = 0
        OR o.coupon_from > transaction_timestamp() OR o.coupon_to <= transaction_timestamp()
        OR code_count >= o.coupon_per_person
        OR (o.partner_id IS NOT NULL AND o.partner_id <> p_partner)
        OR o.currency <> p_currency OR p_amount < o.min_amount
        OR p_amount > coalesce(o.max_amount, p_amount) THEN
        RETURN;
    END IF;
    discount := coalesce(o.value, div(p_amount::numeric * o.share_ppm, 1000000)::bigint);
    discount := least(discount, coalesce(o.cap, discount));
    IF discount <= 0 OR discount >= p_amount THEN
        discount := NULL;
        RETURN;
    END IF;
    outcome := CASE WHEN market.offer_now(o.state, o.starts_at, o.ends_at, o.partner_id)
            <> 'running' OR o.used + o.reserved + discount > o.budget
            OR mine_count >= o.person_count OR mine_sum + discount > o.person_amount
        THEN 'NOT_AVAILABLE' ELSE 'OK' END;
END;
$$;

-- As above, and counts the failures of a person: after `p_max` in an hour every further try
-- is ATTEMPTS, also with a right code (MKT-091).
CREATE FUNCTION market.try_coupon(p_party text, p_hash text, p_partner text, p_amount bigint,
    p_currency text, p_max integer, OUT outcome text, OUT discount bigint)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7387, hashtext(p_party));
    IF (SELECT count(*) FROM market.coupon_failure AS f WHERE f.party_id = p_party
            AND f.at > transaction_timestamp() - interval '1 hour') >= least(p_max, 20) THEN
        outcome := 'ATTEMPTS';
        RETURN;
    END IF;
    SELECT w.outcome, w.discount INTO outcome, discount
    FROM market.coupon_worth(p_hash, p_party, p_partner, p_amount, p_currency) AS w;
    IF outcome = 'INVALID' THEN
        INSERT INTO market.coupon_failure (party_id) VALUES (p_party);
    END IF;
END;
$$;

-- The discount of a request is what the coupon gives, and a submission reserves the use and
-- the budget in the same transaction (MKT-092, MKT-093).
CREATE FUNCTION market.guard_use() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    worth record;
    offer text;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.discount <> 0 OR NEW.coupon_hash IS NOT NULL THEN
            RAISE EXCEPTION 'a request begins without a discount' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.discount, NEW.coupon_hash) IS DISTINCT FROM (OLD.discount, OLD.coupon_hash) THEN
        IF OLD.state NOT IN ('open', 'reviewing') OR NEW.state <> 'reviewing' THEN
            RAISE EXCEPTION 'what the customer sees cannot change' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.coupon_hash IS NOT NULL THEN
            SELECT w.outcome, w.discount INTO worth FROM market.coupon_worth(NEW.coupon_hash,
                NEW.party_id, NEW.partner_id, NEW.amount, NEW.currency) AS w;
            IF worth.outcome <> 'OK' OR worth.discount IS DISTINCT FROM NEW.discount THEN
                RAISE EXCEPTION 'no such discount' USING ERRCODE = 'WC003';
            END IF;
        END IF;
    END IF;
    IF OLD.state = 'reviewing' AND NEW.state = 'processing' AND NEW.coupon_hash IS NOT NULL THEN
        SELECT c.offer_id INTO offer FROM market.coupon AS c WHERE c.code_hash = NEW.coupon_hash;
        PERFORM 1 FROM market.offer AS f WHERE f.id = offer FOR UPDATE;
        PERFORM 1 FROM market.coupon AS c WHERE c.code_hash = NEW.coupon_hash FOR UPDATE;
        SELECT w.outcome, w.discount INTO worth FROM market.coupon_worth(NEW.coupon_hash,
            NEW.party_id, NEW.partner_id, NEW.amount, NEW.currency) AS w;
        IF worth.outcome <> 'OK' OR worth.discount IS DISTINCT FROM NEW.discount THEN
            RAISE EXCEPTION 'the coupon cannot be used now' USING ERRCODE = 'WC003';
        END IF;
        UPDATE market.coupon AS c SET uses_left = c.uses_left - 1
        WHERE c.code_hash = NEW.coupon_hash;
        UPDATE market.offer AS f SET reserved = f.reserved + NEW.discount WHERE f.id = offer;
        INSERT INTO market.coupon_use (request_id, code_hash, offer_id, party_id, discount,
            state)
        VALUES (NEW.id, NEW.coupon_hash, offer, NEW.party_id, NEW.discount, 'reserved');
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_use BEFORE INSERT OR UPDATE ON market.payment_request
    FOR EACH ROW EXECUTE FUNCTION market.guard_use();
ALTER TABLE market.payment_request ENABLE ALWAYS TRIGGER guard_use;

-- At the known end of a payment: confirms or frees its coupon use. A discount of the
-- institution is owed to the shop and waits like any benefit under `p_reward`.
CREATE FUNCTION market.settle_discount(p_request text, p_reward text) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r market.payment_request;
    u market.coupon_use;
    o market.offer;
BEGIN
    SELECT x.* INTO r FROM market.payment_request AS x WHERE x.id = p_request;
    IF r.state NOT IN ('paid', 'not_paid') THEN
        RETURN;
    END IF;
    IF r.movement_id IS NOT NULL THEN
        PERFORM pg_advisory_xact_lock(7385, hashtext(r.movement_id));
    END IF;
    SELECT f.* INTO o FROM market.offer AS f WHERE f.id =
        (SELECT x.offer_id FROM market.coupon_use AS x WHERE x.request_id = p_request)
    FOR UPDATE;
    SELECT x.* INTO u FROM market.coupon_use AS x WHERE x.request_id = p_request FOR UPDATE;
    IF u.request_id IS NULL OR u.state <> 'reserved' THEN
        RETURN;
    END IF;
    UPDATE market.coupon_use AS x
    SET state = CASE WHEN r.state = 'paid' THEN 'confirmed' ELSE 'freed' END
    WHERE x.request_id = p_request;
    IF r.state = 'not_paid' THEN
        UPDATE market.coupon AS c SET uses_left = c.uses_left + 1 WHERE c.code_hash = u.code_hash;
        UPDATE market.offer AS f SET reserved = f.reserved - u.discount WHERE f.id = o.id;
    ELSIF o.borne_by = 'partner' THEN
        UPDATE market.offer AS f SET used = f.used + u.discount,
            reserved = f.reserved - u.discount,
            state = CASE WHEN f.used + u.discount = f.budget THEN 'ended' ELSE f.state END
        WHERE f.id = o.id;
    ELSE
        INSERT INTO market.benefit (offer_id, source_movement, party_id, shop_id, source_amount,
            source_currency, original, value, state, due_at, reward_movement)
        SELECT o.id, r.movement_id, u.party_id, p.shop_id, r.amount - r.discount, r.currency,
            u.discount, market.left_of(u.discount, r.movement_id, r.amount - r.discount),
            CASE WHEN market.left_of(u.discount, r.movement_id, r.amount - r.discount) = 0
                THEN 'cancelled' ELSE 'pending' END, date_trunc('milliseconds',
                transaction_timestamp()) + make_interval(days => o.hold_days), p_reward
        FROM market.partner AS p WHERE p.id = r.partner_id;
        -- What was given back before the payment's end is not held in the budget.
        UPDATE market.offer AS f SET reserved = f.reserved
            - (u.discount - market.left_of(u.discount, r.movement_id, r.amount - r.discount))
        WHERE f.id = o.id;
    END IF;
END;
$$;

-- An offer with its coupon terms; the only way in for the module. The code of a common coupon
-- arrives as its keyed hash.
CREATE FUNCTION market.put_campaign(
    p_new boolean, p_id text, p_partner text, p_terms_ref text, p_terms jsonb,
    p_first text, p_second text, OUT outcome text, OUT state text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    n market.offer;
BEGIN
    n := jsonb_populate_record(NULL::market.offer, p_terms);
    IF n.benefit = 'coupon' AND (num_nulls(n.coupon_kind, n.coupon_uses, n.coupon_per_person,
            n.coupon_from, n.coupon_to, n.borne_by) > 0 OR n.coupon_to <= n.coupon_from) THEN
        RAISE EXCEPTION 'a coupon offer needs its terms' USING ERRCODE = 'WC003';
    END IF;
    IF n.benefit = 'coupon' AND n.borne_by = 'partner' AND p_partner IS NULL THEN
        outcome := 'PARTNER';
        RETURN;
    END IF;
    -- Codes that are out keep their terms: kind, uses, bearer and the common code.
    IF NOT p_new AND n.benefit = 'coupon' AND EXISTS (SELECT 1 FROM market.offer AS o
        WHERE o.id = p_id AND ((o.coupon_kind, o.coupon_uses, o.borne_by)
            IS DISTINCT FROM (n.coupon_kind, n.coupon_uses, n.borne_by)
            OR (n.coupon_kind = 'common' AND NOT EXISTS (SELECT 1 FROM market.coupon AS c
                WHERE c.offer_id = o.id AND c.code_hash = p_terms ->> 'couponHash')))) THEN
        outcome := 'FIXED';
        RETURN;
    END IF;
    SELECT d.outcome, d.state INTO outcome, state FROM market.put_offer(p_new, p_id, p_partner,
        p_terms_ref, p_terms, p_first, p_second) AS d;
    IF outcome <> 'OK' OR n.benefit <> 'coupon' THEN
        RETURN;
    END IF;
    UPDATE market.offer AS f SET coupon_kind = n.coupon_kind, coupon_uses = n.coupon_uses,
        coupon_per_person = n.coupon_per_person, coupon_from = n.coupon_from,
        coupon_to = n.coupon_to, borne_by = n.borne_by
    WHERE f.id = p_id;
    IF n.coupon_kind = 'common' AND p_new THEN
        INSERT INTO market.coupon (code_hash, offer_id, kind, uses_total, uses_left)
        VALUES (p_terms ->> 'couponHash', p_id, 'common', n.coupon_uses, n.coupon_uses);
    END IF;
END;
$$;
REVOKE EXECUTE ON FUNCTION market.put_offer(boolean, text, text, text, jsonb, text, text)
    FROM market_write;

-- A single code for each offer that the completed movement matches, once (MKT-090).
CREATE FUNCTION market.issue_coupons(
    p_offers text[], p_hashes text[], p_party text, p_type text, p_source text,
    p_amount bigint, p_currency text, p_completed timestamptz,
    p_level text, p_segments text[], p_tags text[]
) RETURNS TABLE (offer text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    o market.offer;
    asked record;
    had text;
BEGIN
    IF num_nulls(p_party, p_type, p_source, p_amount, p_currency, p_completed) > 0
        OR p_amount <= 0 THEN
        RAISE EXCEPTION 'a value is missing' USING ERRCODE = 'WC003';
    END IF;
    FOR asked IN SELECT u.id, u.hash FROM unnest(p_offers, p_hashes) AS u (id, hash)
        ORDER BY u.id
    LOOP
        SELECT f.* INTO o FROM market.offer AS f WHERE f.id = asked.id FOR UPDATE;
        offer := o.id;
        SELECT c.code_hash INTO had FROM market.coupon AS c
        WHERE c.offer_id = o.id AND c.source_movement = p_source;
        IF had = asked.hash THEN
            RETURN NEXT;
        END IF;
        CONTINUE WHEN had IS NOT NULL OR o.id IS NULL OR o.coupon_kind IS DISTINCT FROM 'single'
            OR o.movement_type <> p_type OR o.amount_currency <> p_currency
            OR p_amount < o.min_amount OR p_amount > coalesce(o.max_amount, p_amount)
            OR p_completed < o.starts_at OR p_completed >= o.ends_at OR o.state <> 'open'
            OR (o.level IS NOT NULL AND o.level IS DISTINCT FROM p_level)
            OR (o.segment IS NOT NULL AND NOT coalesce(o.segment = ANY (p_segments), false))
            OR NOT o.tags <@ coalesce(p_tags, '{}')
            OR (SELECT count(*) FROM market.coupon AS c
                WHERE c.offer_id = o.id AND c.party_id = p_party) >= o.person_count;
        INSERT INTO market.coupon (code_hash, offer_id, kind, party_id, source_movement,
            uses_total, uses_left)
        VALUES (asked.hash, o.id, 'single', p_party, p_source, 1, 1);
        RETURN NEXT;
    END LOOP;
END;
$$;

CREATE TABLE market.offer_notice (
    offer_id text NOT NULL REFERENCES market.offer (id),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    cause_id uuid NOT NULL,
    PRIMARY KEY (offer_id, party_id)
);
SELECT kit.keep('market.offer_notice', 'history');

-- Refunds never pass what the customer paid, which is the amount less the discount.
CREATE OR REPLACE FUNCTION market.reserve_refund(
    p_request text, p_partner text, p_movement text, p_caller text, p_key text,
    p_amount bigint, p_currency text,
    OUT outcome text, OUT movement text, OUT payment text, OUT party text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    paid market.payment_request;
    asked market.refund;
BEGIN
    IF num_nulls(p_partner, p_request, p_amount, p_currency) > 0 THEN
        RAISE EXCEPTION 'a value is missing' USING ERRCODE = 'WC003';
    END IF;
    PERFORM pg_advisory_xact_lock(7383, hashtext(p_caller || ' ' || p_key));
    SELECT r.* INTO paid FROM market.payment_request AS r
    WHERE r.id = p_request AND r.partner_id = p_partner FOR UPDATE;
    SELECT f.* INTO asked FROM market.refund AS f
    WHERE f.caller = p_caller AND f.request_key = p_key;
    payment := paid.movement_id;
    party := paid.party_id;
    IF asked.movement_id IS NOT NULL THEN
        movement := asked.movement_id;
        outcome := CASE WHEN paid.id IS NULL OR asked.request_id <> p_request
            OR asked.amount <> p_amount OR paid.currency <> p_currency THEN 'KEY_REUSED'
            ELSE upper(asked.state) END;
    ELSIF paid.id IS NULL THEN
        outcome := 'NOT_FOUND';
    ELSIF paid.state <> 'paid' OR paid.currency <> p_currency OR p_amount <= 0
        OR p_amount > paid.amount - paid.discount - paid.refunded THEN
        outcome := 'NOT_POSSIBLE';
    ELSE
        INSERT INTO market.refund (movement_id, request_id, caller, request_key, amount, state)
        VALUES (p_movement, p_request, p_caller, p_key, p_amount, 'asked');
        UPDATE market.payment_request AS r SET refunded = r.refunded + p_amount
        WHERE r.id = p_request;
        movement := p_movement;
        outcome := 'NEW';
    END IF;
END;
$$;

DROP FUNCTION market.lock_request(text, text);
CREATE FUNCTION market.lock_request(p_id text, p_movement text)
RETURNS TABLE (id text, partner_id text, mini_app_id text, state text, party_id text,
    quote_id text, movement_id text, currency text, amount bigint, discount bigint,
    payable boolean, quoted boolean)
LANGUAGE sql VOLATILE AS $$
SELECT r.id, r.partner_id, r.mini_app_id, r.state, r.party_id, r.quote_id, r.movement_id,
    r.currency, r.amount, r.discount, r.expires_at > transaction_timestamp(),
    coalesce(r.quote_expires_at > transaction_timestamp(), false)
FROM market.payment_request AS r
WHERE r.id = p_id OR r.movement_id = p_movement FOR UPDATE
$$;

GRANT EXECUTE ON FUNCTION
    market.lock_request(text, text),
    market.redeem_points(text, text, text, text, bigint, bigint, text, bigint, text),
    market.finish_redemption(text, boolean, text),
    market.expire_points(text[]),
    market.notice_expiring(integer, bigint),
    market.try_coupon(text, text, text, bigint, text, integer),
    market.settle_discount(text, text),
    market.put_campaign(boolean, text, text, text, jsonb, text, text),
    market.issue_coupons(text[], text[], text, text, text, bigint, text, timestamptz, text,
        text[], text[])
    TO market_write;
