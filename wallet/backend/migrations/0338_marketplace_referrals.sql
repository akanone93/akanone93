-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What points pay for (MKT-082), the jobs that ask again, marketing that is tried again, and
-- referrals (MKT-110 to MKT-114).

ALTER TABLE market.redemption
    ADD COLUMN target text NOT NULL DEFAULT 'wallet'
        CHECK (target IN ('wallet', 'fee', 'coupon')),
    ADD COLUMN fee_movement text CHECK (fee_movement ~ '^mov_[0-9a-hjkmnp-tv-z]{26}$'),
    ADD COLUMN offer_id text REFERENCES market.offer (id),
    ADD COLUMN code_hash text CHECK (code_hash ~ '^[0-9a-f]{64}$'),
    ADD COLUMN tried_at timestamptz,
    -- `movement` has answered and nothing is left to do but to wait for the end.
    ADD COLUMN answered boolean NOT NULL DEFAULT false,
    ADD CONSTRAINT redemption_target CHECK ((target = 'fee') = (fee_movement IS NOT NULL)
        AND (target = 'coupon') = (offer_id IS NOT NULL)
        AND (target = 'coupon') = (code_hash IS NOT NULL));
-- A fee is paid with points once.
CREATE UNIQUE INDEX redemption_fee ON market.redemption (fee_movement)
    WHERE target = 'fee' AND state <> 'refused';
CREATE INDEX redemption_open ON market.redemption (tried_at, movement_id)
    WHERE state = 'asked' AND NOT answered;
CREATE INDEX redemption_offer ON market.redemption (offer_id, party_id)
    WHERE offer_id IS NOT NULL;

-- The only way in for a redemption. Adds FEE and OFFER to the outcomes of redeem_points.
-- Offers are locked before the points of a person.
CREATE FUNCTION market.redeem_for(
    p_movement text, p_party text, p_caller text, p_key text, p_points bigint, p_min bigint,
    p_points_currency text, p_value bigint, p_currency text, p_target text, p_fee_movement text,
    p_fee bigint, p_offer text, p_code_hash text,
    OUT outcome text, OUT movement text, OUT value bigint, OUT currency text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    had market.redemption;
    o market.offer;
    out_there bigint;
    mine bigint;
BEGIN
    IF p_target NOT IN ('wallet', 'fee', 'coupon') THEN
        RAISE EXCEPTION 'no such target' USING ERRCODE = 'WC003';
    END IF;
    IF p_target = 'coupon' THEN
        SELECT f.* INTO o FROM market.offer AS f WHERE f.id = p_offer FOR NO KEY UPDATE;
    END IF;
    IF p_target = 'fee' THEN
        -- The free fee offer of the same movement is granted before or after, never beside.
        PERFORM pg_advisory_xact_lock(7385, hashtext(p_fee_movement));
    END IF;
    PERFORM pg_advisory_xact_lock(7386, hashtext(p_party));
    SELECT r.* INTO had FROM market.redemption AS r
    WHERE r.caller = p_caller AND r.request_key = p_key;
    IF had.movement_id IS NOT NULL THEN
        IF (had.target, had.fee_movement, had.offer_id)
            IS DISTINCT FROM (p_target, p_fee_movement, p_offer) THEN
            outcome := 'KEY_REUSED';
            RETURN;
        END IF;
    ELSIF p_target = 'fee' THEN
        IF p_fee IS NULL OR p_value > p_fee
            OR EXISTS (SELECT 1 FROM market.redemption AS r
                WHERE r.fee_movement = p_fee_movement AND r.target = 'fee'
                    AND r.state <> 'refused')
            OR EXISTS (SELECT 1 FROM market.benefit AS b
                JOIN market.offer AS f ON f.id = b.offer_id
                WHERE b.source_movement = p_fee_movement AND f.benefit = 'free_fee'
                    AND b.state NOT IN ('cancelled', 'refused')) THEN
            outcome := 'FEE';
            RETURN;
        END IF;
    ELSIF p_target = 'coupon' THEN
        -- Coupons that points have bought and that can still be used keep their budget.
        SELECT count(*) INTO out_there FROM market.redemption AS r
        WHERE r.offer_id = p_offer AND (r.state = 'asked' OR EXISTS (
            SELECT 1 FROM market.coupon AS c WHERE c.offer_id = r.offer_id
                AND c.source_movement = r.movement_id AND c.uses_left > 0));
        SELECT (SELECT count(*) FROM market.coupon AS c
                WHERE c.offer_id = p_offer AND c.party_id = p_party)
            + (SELECT count(*) FROM market.redemption AS r
                WHERE r.offer_id = p_offer AND r.party_id = p_party AND r.state = 'asked')
        INTO mine;
        IF o.id IS NULL OR o.benefit <> 'coupon' OR o.coupon_kind IS DISTINCT FROM 'single'
            OR o.borne_by IS DISTINCT FROM 'partner' OR o.value IS DISTINCT FROM p_value
            OR o.currency <> p_currency OR coalesce(o.cap, o.value) < o.value
            OR o.coupon_to <= transaction_timestamp()
            OR market.offer_now(o.state, o.starts_at, o.ends_at, o.partner_id) <> 'running'
            OR o.used + o.reserved + (out_there + 1) * o.value > o.budget
            OR mine >= o.person_count THEN
            outcome := 'OFFER';
            RETURN;
        END IF;
    END IF;
    SELECT d.outcome, d.movement, d.value, d.currency INTO outcome, movement, value, currency
    FROM market.redeem_points(p_movement, p_party, p_caller, p_key, p_points, p_min,
        p_points_currency, p_value, p_currency) AS d;
    IF outcome = 'NEW' AND p_target <> 'wallet' THEN
        UPDATE market.redemption AS r SET target = p_target, fee_movement = p_fee_movement,
            offer_id = p_offer, code_hash = p_code_hash
        WHERE r.movement_id = p_movement;
    END IF;
END;
$$;
REVOKE EXECUTE ON FUNCTION market.redeem_points(text, text, text, text, bigint, bigint, text,
    bigint, text) FROM market_write;

-- A coupon that points bought works once its points are booked, and only then.
CREATE FUNCTION market.issue_bought() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.target = 'coupon' AND NEW.state = 'done' AND OLD.state = 'asked' THEN
        INSERT INTO market.coupon (code_hash, offer_id, kind, party_id, source_movement,
            uses_total, uses_left)
        VALUES (NEW.code_hash, NEW.offer_id, 'single', NEW.party_id, NEW.movement_id, 1, 1);
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER issue_bought AFTER UPDATE ON market.redemption
    FOR EACH ROW EXECUTE FUNCTION market.issue_bought();
ALTER TABLE market.redemption ENABLE ALWAYS TRIGGER issue_bought;

-- The end of a redemption, with the offer of a coupon locked before the points.
CREATE FUNCTION market.end_redemption(p_movement text, p_done boolean, p_take text)
RETURNS TABLE (party text, points bigint)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
BEGIN
    PERFORM 1 FROM market.offer AS f WHERE f.id =
        (SELECT r.offer_id FROM market.redemption AS r WHERE r.movement_id = p_movement)
    FOR KEY SHARE;
    RETURN QUERY SELECT d.party, d.points
        FROM market.finish_redemption(p_movement, p_done, p_take) AS d;
END;
$$;
REVOKE EXECUTE ON FUNCTION market.finish_redemption(text, boolean, text) FROM market_write;

-- Redemptions without an answer, the longest untried first.
CREATE FUNCTION market.start_redemptions(p_limit bigint)
RETURNS TABLE (movement text, party text, points_currency text, points bigint, currency text,
    value bigint, target text, offer text)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS (
        SELECT r.movement_id FROM market.redemption AS r
        WHERE r.state = 'asked' AND NOT r.answered
        ORDER BY r.tried_at NULLS FIRST, r.movement_id LIMIT p_limit FOR UPDATE SKIP LOCKED
    )
    UPDATE market.redemption AS r SET tried_at = clock_timestamp()
    FROM due WHERE r.movement_id = due.movement_id
    RETURNING r.movement_id, r.party_id, r.points_currency, r.points, r.currency, r.value,
        r.target, r.offer_id;
$$;

CREATE FUNCTION market.redemption_answered(p_movement text) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE market.redemption AS r SET answered = true
    WHERE r.movement_id = p_movement AND r.state = 'asked' AND NOT r.answered;
$$;

ALTER TABLE market.points_take ADD COLUMN tried_at timestamptz;
CREATE INDEX points_take_open ON market.points_take (tried_at, movement_id)
    WHERE state = 'asked';
CREATE FUNCTION market.start_takes(p_limit bigint)
RETURNS TABLE (movement text, party text, currency text, points bigint)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS (
        SELECT t.movement_id FROM market.points_take AS t WHERE t.state = 'asked'
        ORDER BY t.tried_at NULLS FIRST, t.movement_id LIMIT p_limit FOR UPDATE SKIP LOCKED
    )
    UPDATE market.points_take AS t SET tried_at = clock_timestamp()
    FROM due WHERE t.movement_id = due.movement_id
    RETURNING t.movement_id, t.party_id, t.currency, t.points;
$$;

-- Marketing that has not arrived yet (MKT-076).
CREATE TABLE market.marketing (
    offer_id text NOT NULL REFERENCES market.offer (id),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    state text NOT NULL DEFAULT 'waiting' CHECK (state IN ('waiting', 'sent', 'dropped')),
    tries integer NOT NULL DEFAULT 0 CHECK (tries BETWEEN 0 AND 10),
    tried_at timestamptz,
    cause_id uuid NOT NULL,
    PRIMARY KEY (offer_id, party_id)
);
CREATE INDEX marketing_waiting ON market.marketing (tried_at) WHERE state = 'waiting';
SELECT kit.keep('market.marketing', 'state');

-- Takes messages to try and counts the try before it is made.
CREATE FUNCTION market.start_marketing(p_limit bigint, p_max integer)
RETURNS TABLE (offer text, party text, running boolean)
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS (
        SELECT m.offer_id, m.party_id FROM market.marketing AS m
        WHERE m.state = 'waiting' AND m.tries < p_max
        ORDER BY m.tried_at NULLS FIRST, m.offer_id, m.party_id
        LIMIT p_limit FOR UPDATE SKIP LOCKED
    )
    UPDATE market.marketing AS m SET tries = m.tries + 1, tried_at = clock_timestamp()
    FROM due JOIN market.offer AS f ON f.id = due.offer_id
    WHERE m.offer_id = due.offer_id AND m.party_id = due.party_id
    RETURNING m.offer_id, m.party_id,
        market.offer_now(f.state, f.starts_at, f.ends_at, f.partner_id) = 'running';
$$;

GRANT EXECUTE ON FUNCTION
    market.redeem_for(text, text, text, text, bigint, bigint, text, bigint, text, text, text,
        bigint, text, text),
    market.end_redemption(text, boolean, text),
    market.start_redemptions(bigint),
    market.redemption_answered(text),
    market.start_takes(bigint),
    market.start_marketing(bigint, integer)
    TO market_write;

-- Referrals (MKT-110 to MKT-114). A code is shared by its owner and is no secret.
CREATE TABLE market.referral_link (
    party_id text PRIMARY KEY CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    code text NOT NULL UNIQUE CHECK (code ~ '^[0-9a-f]{16}$'),
    cause_id uuid NOT NULL
);
SELECT kit.keep('market.referral_link', 'history');
REVOKE INSERT ON market.referral_link FROM market_write;

CREATE TABLE market.referral (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    referrer_id text NOT NULL REFERENCES market.referral_link (party_id),
    referee_id text NOT NULL UNIQUE CHECK (referee_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    state text NOT NULL DEFAULT 'linked'
        CHECK (state IN ('linked', 'qualified', 'lapsed', 'rewarded', 'refused')),
    reason text,
    linked_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    movement_id text UNIQUE CHECK (movement_id ~ '^mov_[0-9a-hjkmnp-tv-z]{26}$'),
    amount bigint CHECK (amount > 0),
    currency text CHECK (currency ~ '^[A-Z]{3}$'),
    reward_referrer text UNIQUE,
    reward_referee text UNIQUE,
    granted_at timestamptz,
    tried_at timestamptz,
    cause_id uuid NOT NULL,
    CONSTRAINT referral_self CHECK (referrer_id <> referee_id),
    CONSTRAINT referral_used CHECK ((state = 'linked' OR state = 'lapsed')
        = (movement_id IS NULL)),
    CONSTRAINT referral_granted CHECK (num_nulls(reward_referrer, reward_referee, granted_at)
        IN (0, 3) AND (state <> 'rewarded' OR granted_at IS NOT NULL))
);
CREATE INDEX referral_referrer ON market.referral (referrer_id, granted_at);
CREATE INDEX referral_state ON market.referral (state, tried_at);
SELECT kit.keep('market.referral', 'state');
REVOKE INSERT, UPDATE ON market.referral FROM market_write;

-- The second side of a referral earns under an ID that follows from the movement, so that a
-- refund reaches both.
CREATE FUNCTION market.mirror(p_movement text) RETURNS text
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT 'mov_0' || left(md5('referee|' || p_movement), 25);
$$;

-- The link of a person, made once. Nothing for a person whose own referral was refused
-- because of a tie: such a person does not refer others.
CREATE FUNCTION market.make_referral_link(p_party text, p_code text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM market.referral AS r WHERE r.referee_id = p_party
            AND r.state = 'refused' AND r.reason <> 'referral.reversed') THEN
        RETURN NULL;
    END IF;
    INSERT INTO market.referral_link (party_id, code) VALUES (p_party, p_code)
    ON CONFLICT (party_id) DO NOTHING;
    RETURN (SELECT l.code FROM market.referral_link AS l WHERE l.party_id = p_party);
END;
$$;

-- Links a new person once, to the first link used. OK or NONE.
CREATE FUNCTION market.link_referee(p_code text, p_referee text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    referrer text;
BEGIN
    SELECT l.party_id INTO referrer FROM market.referral_link AS l WHERE l.code = p_code;
    IF referrer IS NULL OR referrer = p_referee THEN
        RETURN 'NONE';
    END IF;
    INSERT INTO market.referral (referrer_id, referee_id) VALUES (referrer, p_referee)
    ON CONFLICT (referee_id) DO NOTHING;
    RETURN 'OK';
END;
$$;

-- Gives the second side the whole chain of a first use, but for the link named.
CREATE FUNCTION market.mirror_chain(p_first text, p_but text) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH RECURSIVE chain (link, source, currency, amount, depth) AS (
        SELECT l.link_movement, l.source_movement, l.currency, l.amount, 1
        FROM market.source_link AS l WHERE l.source_movement = p_first
        UNION ALL
        SELECT l.link_movement, l.source_movement, l.currency, l.amount, c.depth + 1
        FROM chain AS c JOIN market.source_link AS l ON l.source_movement = c.link
        WHERE c.depth < 8
    )
    INSERT INTO market.source_link (link_movement, source_movement, currency, amount)
    SELECT market.mirror(c.link), market.mirror(c.source), c.currency, c.amount
    FROM chain AS c WHERE c.link IS DISTINCT FROM p_but
    ON CONFLICT (link_movement) DO NOTHING;
$$;

-- The first real use (MKT-113): enough money, in time, to somebody who is not the referrer.
CREATE FUNCTION market.qualify_referral(p_referee text, p_payee text, p_movement text,
    p_amount bigint, p_currency text, p_min bigint, p_min_currency text, p_days integer,
    p_at timestamptz) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r market.referral;
BEGIN
    IF num_nulls(p_referee, p_movement, p_amount, p_currency, p_min, p_min_currency,
            p_days, p_at) > 0 THEN
        RAISE EXCEPTION 'a value is missing' USING ERRCODE = 'WC003';
    END IF;
    SELECT x.* INTO r FROM market.referral AS x WHERE x.referee_id = p_referee FOR UPDATE;
    IF r.id IS NULL OR r.state <> 'linked' OR p_payee IS NULL OR p_payee = r.referee_id
        OR p_payee = r.referrer_id OR p_currency <> p_min_currency OR p_amount < p_min
        OR p_min <= 0 OR p_at < date_trunc('milliseconds', r.linked_at)
        OR p_at >= r.linked_at + make_interval(days => p_days)
        OR EXISTS (SELECT 1 FROM market.referral AS x WHERE x.movement_id = p_movement) THEN
        RETURN;
    END IF;
    PERFORM pg_advisory_xact_lock(7385, hashtext(p_movement));
    UPDATE market.referral AS x SET state = 'qualified', movement_id = p_movement,
        amount = p_amount, currency = p_currency WHERE x.id = r.id;
    PERFORM market.mirror_chain(p_movement, NULL);
END;
$$;

-- What was given back of a first use also reaches the second side.
CREATE FUNCTION market.link_mirror(p_source text, p_link text, p_amount bigint,
    p_currency text, p_take text) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_first text := market.chain_start(p_source);
BEGIN
    IF EXISTS (SELECT 1 FROM market.referral AS x WHERE x.movement_id = v_first) THEN
        PERFORM market.mirror_chain(v_first, p_link);
        PERFORM market.link_source(market.mirror(p_source), market.mirror(p_link), p_amount,
            p_currency, p_take);
    END IF;
END;
$$;

-- Qualified referrals that wait for their checks, the longest untried first; ends those
-- whose window has passed.
CREATE FUNCTION market.due_referrals(p_days integer, p_limit bigint)
RETURNS TABLE (id text, referrer text, referee text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
BEGIN
    -- The window is never shorter than the least that can be set: a lapse is final.
    p_days := CASE WHEN p_days IS NOT NULL THEN greatest(p_days, 7) END;
    UPDATE market.referral AS x SET state = 'lapsed' WHERE x.id IN (
        SELECT y.id FROM market.referral AS y WHERE y.state = 'linked'
            AND y.linked_at + make_interval(days => p_days) <= transaction_timestamp()
        LIMIT p_limit FOR UPDATE SKIP LOCKED);
    RETURN QUERY
    WITH due AS (
        SELECT y.id FROM market.referral AS y
        WHERE y.state = 'qualified' AND y.granted_at IS NULL
        ORDER BY y.tried_at NULLS FIRST, y.id LIMIT p_limit FOR UPDATE SKIP LOCKED
    )
    UPDATE market.referral AS x SET tried_at = clock_timestamp() FROM due WHERE x.id = due.id
    RETURNING x.id::text, x.referrer_id, x.referee_id;
END;
$$;

CREATE FUNCTION market.refuse_referral(p_id text, p_reason text) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE market.referral AS x SET state = 'refused', reason = p_reason
    WHERE x.id = p_id::uuid AND x.state = 'qualified';
    RETURN FOUND;
END;
$$;

-- Reserves both rewards from the running offer for referrals, or neither. GRANTED, LIMIT,
-- REVERSED, NO_OFFER or DONE.
CREATE FUNCTION market.reward_referral(p_id text, p_referrer_movement text,
    p_referee_movement text, p_max integer) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    r market.referral;
    o market.offer;
    worth bigint;
    part bigint;
    side record;
BEGIN
    SELECT x.* INTO r FROM market.referral AS x WHERE x.id = p_id::uuid;
    IF r.id IS NULL THEN
        RETURN 'DONE';
    END IF;
    PERFORM pg_advisory_xact_lock(7388, hashtext(r.referrer_id));
    PERFORM pg_advisory_xact_lock(7385, hashtext(r.movement_id));
    PERFORM pg_advisory_xact_lock(7385, hashtext(market.mirror(r.movement_id)));
    SELECT x.* INTO r FROM market.referral AS x WHERE x.id = p_id::uuid FOR UPDATE;
    IF r.state <> 'qualified' OR r.granted_at IS NOT NULL THEN
        RETURN 'DONE';
    END IF;
    IF (SELECT count(*) FROM market.referral AS x WHERE x.referrer_id = r.referrer_id
            AND x.state IN ('qualified', 'rewarded')
            AND x.granted_at > transaction_timestamp() - interval '365 days')
        >= least(p_max, 100) THEN
        RETURN 'LIMIT';
    END IF;
    SELECT f.* INTO o FROM market.offer AS f
    WHERE f.movement_type = 'referral' AND f.ends_at > transaction_timestamp()
        AND f.partner_id IS NULL AND f.level IS NULL AND f.segment IS NULL AND f.tags = '{}'
        AND f.benefit IN ('cashback', 'points') AND f.value IS NOT NULL
        AND market.offer_now(f.state, f.starts_at, f.ends_at, f.partner_id) = 'running'
    ORDER BY f.id LIMIT 1 FOR UPDATE;
    IF o.id IS NULL THEN
        RETURN 'NO_OFFER';
    END IF;
    worth := least(o.value, coalesce(o.cap, o.value));
    IF o.budget - o.used - o.reserved < 2 * worth THEN
        RETURN 'NO_OFFER';
    END IF;
    FOR side IN SELECT u.party FROM unnest(ARRAY[r.referrer_id, r.referee_id]) AS u (party)
    LOOP
        IF (SELECT count(*) >= o.person_count OR coalesce(sum(b.value), 0) + worth
                > o.person_amount FROM market.benefit AS b
            WHERE b.offer_id = o.id AND b.party_id = side.party
                AND b.state NOT IN ('cancelled', 'refused')) THEN
            RETURN 'NO_OFFER';
        END IF;
    END LOOP;
    part := market.left_of(worth, r.movement_id, r.amount);
    IF part = 0 THEN
        RETURN 'REVERSED';
    END IF;
    INSERT INTO market.benefit (offer_id, source_movement, party_id, source_amount,
        source_currency, original, value, state, due_at, reward_movement)
    SELECT o.id, u.source, u.party, r.amount, r.currency, worth, part, 'pending',
        date_trunc('milliseconds', transaction_timestamp())
            + make_interval(days => o.hold_days), u.reward
    FROM (VALUES (r.movement_id, r.referrer_id, p_referrer_movement),
        (market.mirror(r.movement_id), r.referee_id, p_referee_movement))
        AS u (source, party, reward);
    UPDATE market.offer AS f SET reserved = f.reserved + 2 * part WHERE f.id = o.id;
    UPDATE market.referral AS x SET reward_referrer = p_referrer_movement,
        reward_referee = p_referee_movement, granted_at = transaction_timestamp()
    WHERE x.id = r.id;
    RETURN 'GRANTED';
END;
$$;

-- Referrals whose rewards have reached their end: rewarded when both are paid, refused when
-- one was taken back before it could be paid.
CREATE FUNCTION market.close_referrals(p_limit bigint)
RETURNS TABLE (id text, referrer text, referee text, state text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
BEGIN
    RETURN QUERY
    WITH due AS (
        SELECT y.id, CASE WHEN a.state = 'paid' AND b.state = 'paid' THEN 'rewarded'
            ELSE 'refused' END AS ending
        FROM market.referral AS y
        JOIN market.benefit AS a ON a.reward_movement = y.reward_referrer
        JOIN market.benefit AS b ON b.reward_movement = y.reward_referee
        WHERE y.state = 'qualified' AND y.granted_at IS NOT NULL
            AND ((a.state = 'paid' AND b.state = 'paid')
                OR a.state IN ('cancelled', 'refused') OR b.state IN ('cancelled', 'refused'))
        ORDER BY y.id LIMIT p_limit FOR UPDATE OF y SKIP LOCKED
    )
    UPDATE market.referral AS x SET state = due.ending,
        reason = CASE WHEN due.ending = 'refused' THEN 'referral.reversed' END
    FROM due WHERE x.id = due.id
    RETURNING x.id::text, x.referrer_id, x.referee_id, x.state;
END;
$$;

GRANT EXECUTE ON FUNCTION
    market.make_referral_link(text, text),
    market.link_referee(text, text),
    market.qualify_referral(text, text, text, bigint, text, bigint, text, integer, timestamptz),
    market.link_mirror(text, text, bigint, text, text),
    market.due_referrals(integer, bigint),
    market.refuse_referral(text, text),
    market.reward_referral(text, text, text, integer),
    market.close_referrals(bigint)
    TO market_write;
