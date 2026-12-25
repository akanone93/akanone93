-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Offers, grants and the points that grants earn (MKT-070 to MKT-075, MKT-080, MKT-084).
-- The module reads these tables and changes them only through the functions here: budget,
-- value, hold and debt are decided in the database.

CREATE TABLE market.offer (
    id text PRIMARY KEY CHECK (id ~ '^ofr_[0-9a-hjkmnp-tv-z]{26}$'),
    partner_id text REFERENCES market.partner (id),
    terms_ref text NOT NULL CHECK (terms_ref ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    revision integer NOT NULL CHECK (revision > 0),
    state text NOT NULL CHECK (state IN ('open', 'paused', 'ended')),
    level text CHECK (length(level) <= 100),
    segment text CHECK (length(segment) <= 100),
    tags text[] NOT NULL,
    starts_at timestamptz NOT NULL,
    ends_at timestamptz NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    budget bigint NOT NULL CHECK (budget > 0),
    used bigint NOT NULL DEFAULT 0 CHECK (used >= 0),
    reserved bigint NOT NULL DEFAULT 0 CHECK (reserved >= 0),
    person_count integer NOT NULL CHECK (person_count > 0),
    person_amount bigint NOT NULL CHECK (person_amount > 0),
    movement_type text NOT NULL CHECK (movement_type ~ '^[a-z0-9_]{1,60}$'
        AND movement_type NOT IN ('promotion_credit', 'points_earn', 'points_redeem', 'refund',
            'reversal', 'return')),
    amount_currency text NOT NULL CHECK (amount_currency ~ '^[A-Z]{3}$'),
    min_amount bigint NOT NULL CHECK (min_amount >= 0),
    max_amount bigint CHECK (max_amount >= min_amount),
    benefit text NOT NULL CHECK (benefit IN ('cashback', 'points', 'coupon', 'free_fee')),
    value bigint CHECK (value > 0),
    share_ppm integer CHECK (share_ppm BETWEEN 1 AND 1000000),
    cap bigint CHECK (cap > 0),
    part_allowed boolean NOT NULL,
    hold_days integer NOT NULL CHECK (hold_days BETWEEN 0 AND 60),
    approved_by text NOT NULL,
    approved_second text NOT NULL,
    changed_by text NOT NULL,
    reason_code text CHECK (reason_code ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    cause_id uuid NOT NULL,
    CONSTRAINT offer_budget CHECK (used + reserved <= budget),
    CONSTRAINT offer_period CHECK (ends_at > starts_at),
    CONSTRAINT offer_two CHECK (market.two_staff(approved_by, approved_second)),
    CONSTRAINT offer_value CHECK (CASE benefit WHEN 'free_fee'
        THEN num_nonnulls(value, share_ppm) = 0 AND NOT part_allowed
        ELSE num_nonnulls(value, share_ppm) = 1 END),
    CONSTRAINT offer_points CHECK ((currency LIKE 'XP%' AND currency NOT IN ('XPD', 'XPF', 'XPT'))
        = (benefit = 'points'))
);
CREATE INDEX offer_condition ON market.offer (movement_type, amount_currency, ends_at);
CREATE INDEX offer_partner ON market.offer (partner_id);
CREATE INDEX offer_open ON market.offer (state, ends_at);
SELECT kit.keep('market.offer', 'state');
REVOKE INSERT, UPDATE ON market.offer FROM market_write;

-- What a refund, reversal or return has taken from a source movement (MKT-074).
CREATE TABLE market.source_link (
    link_movement text PRIMARY KEY CHECK (link_movement ~ '^mov_[0-9a-hjkmnp-tv-z]{26}$'),
    source_movement text NOT NULL CHECK (source_movement ~ '^mov_[0-9a-hjkmnp-tv-z]{26}$'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    amount bigint NOT NULL CHECK (amount > 0),
    cause_id uuid NOT NULL,
    CONSTRAINT link_other CHECK (link_movement <> source_movement)
);
CREATE INDEX source_link_source ON market.source_link (source_movement);
SELECT kit.keep('market.source_link', 'history');
REVOKE INSERT ON market.source_link FROM market_write;

-- One row for each source movement and offer, whatever was decided (MKT-073). `shop_id` is
-- set where the value is owed to a shop, not to the person.
CREATE TABLE market.benefit (
    offer_id text NOT NULL REFERENCES market.offer (id),
    source_movement text NOT NULL CHECK (source_movement ~ '^mov_[0-9a-hjkmnp-tv-z]{26}$'),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    shop_id text CHECK (shop_id ~ '^sto_[0-9a-hjkmnp-tv-z]{26}$'),
    source_amount bigint NOT NULL CHECK (source_amount > 0),
    source_currency text NOT NULL CHECK (source_currency ~ '^[A-Z]{3}$'),
    original bigint NOT NULL CHECK (original >= 0),
    value bigint NOT NULL CHECK (value >= 0),
    debt_taken bigint NOT NULL DEFAULT 0 CHECK (debt_taken >= 0),
    -- Money of a benefit that was on its way when its source was given back: staff reverse it.
    owed_back bigint NOT NULL DEFAULT 0 CHECK (owed_back >= 0),
    state text NOT NULL CHECK (state IN ('pending', 'paying', 'paid', 'cancelled', 'refused')),
    due_at timestamptz NOT NULL,
    tried_at timestamptz,
    reward_movement text NOT NULL UNIQUE CHECK (reward_movement ~ '^mov_[0-9a-hjkmnp-tv-z]{26}$'),
    cause_id uuid NOT NULL,
    PRIMARY KEY (offer_id, source_movement),
    CONSTRAINT benefit_value CHECK (value <= original AND debt_taken <= value
        AND owed_back <= value)
);
CREATE INDEX benefit_person ON market.benefit (offer_id, party_id);
CREATE INDEX benefit_party ON market.benefit (party_id, state);
CREATE INDEX benefit_due ON market.benefit (state, due_at);
CREATE INDEX benefit_source ON market.benefit (source_movement);
SELECT kit.keep('market.benefit', 'state');
REVOKE INSERT, UPDATE ON market.benefit FROM market_write;

-- A balance of points is the sum of its open lots and never negative (MKT-080, MKT-084).
CREATE TABLE market.points_account (
    party_id text PRIMARY KEY CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    debt bigint NOT NULL CHECK (debt >= 0),
    cause_id uuid NOT NULL
);
SELECT kit.keep('market.points_account', 'state');
REVOKE INSERT, UPDATE ON market.points_account FROM market_write;

CREATE TABLE market.points_lot (
    id text PRIMARY KEY CHECK (id ~ '^mov_[0-9a-hjkmnp-tv-z]{26}$'),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    currency text NOT NULL CHECK (currency ~ '^XP[A-Z]$'),
    earned bigint NOT NULL CHECK (earned >= 0),
    remaining bigint NOT NULL,
    state text NOT NULL CHECK (state IN ('open', 'used', 'expired')),
    expires_at timestamptz NOT NULL,
    noticed boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    CONSTRAINT lot_remaining CHECK (remaining BETWEEN 0 AND earned)
);
CREATE INDEX lot_party ON market.points_lot (party_id, state, expires_at, id);
CREATE INDEX lot_expiry ON market.points_lot (state, expires_at);
SELECT kit.keep('market.points_lot', 'state');
REVOKE INSERT, UPDATE ON market.points_lot FROM market_write;

-- Points taken without money (expiry, refund): the ledger is told by a points_redeem.
CREATE TABLE market.points_take (
    movement_id text PRIMARY KEY CHECK (movement_id ~ '^mov_[0-9a-hjkmnp-tv-z]{26}$'),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    currency text NOT NULL CHECK (currency ~ '^XP[A-Z]$'),
    points bigint NOT NULL CHECK (points > 0),
    state text NOT NULL CHECK (state IN ('asked', 'done', 'refused')),
    cause_id uuid NOT NULL
);
CREATE INDEX points_take_state ON market.points_take (state, movement_id);
SELECT kit.keep('market.points_take', 'state');
REVOKE INSERT, UPDATE ON market.points_take FROM market_write;

-- The statement of points (MKT-085).
CREATE TABLE market.points_entry (
    seq bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    kind text NOT NULL CHECK (kind IN ('earned', 'redeemed', 'expired', 'deducted', 'restored')),
    points bigint NOT NULL CHECK (points > 0),
    at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', transaction_timestamp()),
    cause_id uuid NOT NULL
);
CREATE INDEX points_entry_party ON market.points_entry (party_id, seq);
SELECT kit.keep('market.points_entry', 'history');
REVOKE INSERT ON market.points_entry FROM market_write;

-- The state of an offer now (§3.5): time and the partner decide beside what is stored.
CREATE FUNCTION market.offer_now(p_state text, p_starts timestamptz, p_ends timestamptz,
    p_partner text) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE
        WHEN p_state = 'ended' OR p_ends <= transaction_timestamp()
            OR EXISTS (SELECT 1 FROM market.partner AS p
                WHERE p.id = p_partner AND p.state = 'ended') THEN 'ended'
        WHEN p_state = 'paused'
            OR EXISTS (SELECT 1 FROM market.partner AS p
                WHERE p.id = p_partner AND p.state <> 'active') THEN 'paused'
        WHEN p_starts > transaction_timestamp() THEN 'scheduled'
        ELSE 'running' END;
$$;

-- A campaign as two members of staff have approved it. Answers OK, NOT_FOUND, ENDED, FIXED
-- (what has grants cannot change), BELOW (budget under what is taken) or PARTNER.
CREATE FUNCTION market.put_offer(
    p_new boolean, p_id text, p_partner text, p_terms_ref text, p_terms jsonb,
    p_first text, p_second text, OUT outcome text, OUT state text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    had market.offer;
    n market.offer;
BEGIN
    IF NOT market.two_staff(p_first, p_second) THEN
        RAISE EXCEPTION 'an offer needs two members of staff' USING ERRCODE = 'WC003';
    END IF;
    SELECT o.* INTO had FROM market.offer AS o WHERE o.id = p_id FOR UPDATE;
    IF (had.id IS NULL) <> p_new THEN
        outcome := 'NOT_FOUND';
        RETURN;
    END IF;
    IF p_partner IS NOT NULL AND NOT EXISTS (SELECT 1 FROM market.partner AS p
        WHERE p.id = p_partner AND p.state = 'active') THEN
        outcome := 'PARTNER';
        RETURN;
    END IF;
    n := jsonb_populate_record(NULL::market.offer, p_terms);
    n.id := p_id;
    n.partner_id := p_partner;
    IF NOT p_new THEN
        IF had.state = 'ended' OR had.ends_at <= transaction_timestamp() THEN
            outcome := 'ENDED';
            RETURN;
        END IF;
        IF had.partner_id IS DISTINCT FROM p_partner OR had.benefit <> n.benefit
            OR had.currency <> n.currency THEN
            outcome := 'FIXED';
            RETURN;
        END IF;
        IF n.budget < had.used + had.reserved THEN
            outcome := 'BELOW';
            RETURN;
        END IF;
        UPDATE market.offer AS o SET terms_ref = p_terms_ref, revision = o.revision + 1,
            level = n.level, segment = n.segment, tags = n.tags, starts_at = n.starts_at,
            ends_at = n.ends_at, budget = n.budget, person_count = n.person_count,
            person_amount = n.person_amount, movement_type = n.movement_type,
            amount_currency = n.amount_currency, min_amount = n.min_amount,
            max_amount = n.max_amount, value = n.value, share_ppm = n.share_ppm, cap = n.cap,
            part_allowed = n.part_allowed, hold_days = n.hold_days, approved_by = p_first,
            approved_second = p_second, changed_by = p_first
        WHERE o.id = p_id;
    ELSE
        INSERT INTO market.offer (id, partner_id, terms_ref, revision, state, level, segment,
            tags, starts_at, ends_at, currency, budget, person_count, person_amount,
            movement_type, amount_currency, min_amount, max_amount, benefit, value, share_ppm,
            cap, part_allowed, hold_days, approved_by, approved_second, changed_by)
        VALUES (p_id, p_partner, p_terms_ref, 1, 'open', n.level, n.segment, n.tags,
            n.starts_at, n.ends_at, n.currency, n.budget, n.person_count, n.person_amount,
            n.movement_type, n.amount_currency, n.min_amount, n.max_amount, n.benefit, n.value,
            n.share_ppm, n.cap, n.part_allowed, n.hold_days, p_first, p_second, p_first);
    END IF;
    SELECT market.offer_now(o.state, o.starts_at, o.ends_at, o.partner_id) INTO state
    FROM market.offer AS o WHERE o.id = p_id;
    outcome := 'OK';
END;
$$;

-- Staff pause a campaign. Answers the state now, or ENDED, SCHEDULED or NOT_FOUND.
CREATE FUNCTION market.pause_offer(p_id text, p_staff text, p_reason text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    had market.offer;
    now_state text;
BEGIN
    IF p_staff IS NULL OR p_staff !~ '^stf_' OR p_reason IS NULL THEN
        RAISE EXCEPTION 'a pause needs staff and a reason' USING ERRCODE = 'WC003';
    END IF;
    SELECT o.* INTO had FROM market.offer AS o WHERE o.id = p_id FOR UPDATE;
    IF had.id IS NULL THEN
        RETURN 'NOT_FOUND';
    END IF;
    now_state := market.offer_now(had.state, had.starts_at, had.ends_at, had.partner_id);
    IF now_state IN ('ended', 'scheduled') THEN
        RETURN upper(now_state);
    END IF;
    UPDATE market.offer AS o SET state = 'paused', changed_by = p_staff, reason_code = p_reason
    WHERE o.id = p_id;
    RETURN 'PAUSED';
END;
$$;

-- What a source has given back: its refunds, less what was given back of those, and so on
-- along the chain, to eight steps (MKT-074).
CREATE FUNCTION market.given_back(p_source text) RETURNS numeric
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    WITH RECURSIVE chain (movement, amount, depth) AS (
        SELECT l.link_movement, l.amount, 1 FROM market.source_link AS l
        WHERE l.source_movement = p_source
        UNION ALL
        SELECT l.link_movement, l.amount, c.depth + 1 FROM chain AS c
        JOIN market.source_link AS l ON l.source_movement = c.movement WHERE c.depth < 8
    )
    SELECT greatest(coalesce(sum(CASE WHEN depth % 2 = 1 THEN amount ELSE -amount END), 0), 0)
    FROM chain;
$$;

-- The first movement of the chain that a movement belongs to.
CREATE FUNCTION market.chain_start(p_movement text) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    WITH RECURSIVE up (movement, depth) AS (
        SELECT p_movement, 0
        UNION ALL
        SELECT l.source_movement, u.depth + 1 FROM up AS u
        JOIN market.source_link AS l ON l.link_movement = u.movement WHERE u.depth < 8
    )
    SELECT movement FROM up ORDER BY depth DESC LIMIT 1;
$$;

-- What is left of a value after what was given back of its source.
CREATE FUNCTION market.left_of(p_value bigint, p_source text, p_amount bigint) RETURNS bigint
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT div(p_value::numeric * greatest(p_amount - market.given_back(p_source), 0),
        p_amount)::bigint;
$$;

-- Grants of one completed movement, for the offers named, in the order of their IDs. Each
-- gets one row for ever; the budget is reserved with it (MKT-071 to MKT-074). Answers for
-- each offer that matches: GRANTED, SAME, NOT_AVAILABLE or CANCELLED.
CREATE FUNCTION market.grant_benefits(
    p_offers text[], p_movements text[], p_party text, p_type text, p_source text,
    p_amount bigint, p_currency text, p_fee bigint, p_completed timestamptz,
    p_level text, p_segments text[], p_tags text[]
) RETURNS TABLE (offer text, outcome text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    o market.offer;
    paid_partner text;
    worth bigint;
    room bigint;
    mine_count bigint;
    mine_sum bigint;
    asked record;
    said text;
    row_state text;
BEGIN
    IF num_nulls(p_party, p_type, p_source, p_amount, p_currency, p_fee, p_completed) > 0 THEN
        RAISE EXCEPTION 'a value is missing' USING ERRCODE = 'WC003';
    END IF;
    IF p_amount <= 0 OR p_fee < 0 THEN
        RAISE EXCEPTION 'no such movement' USING ERRCODE = 'WC003';
    END IF;
    PERFORM pg_advisory_xact_lock(7385, hashtext(p_source));
    -- The partner that was paid is what this module knows, never what it is told.
    SELECT r.partner_id INTO paid_partner FROM market.payment_request AS r
    WHERE r.movement_id = p_source;
    FOR asked IN SELECT u.id, u.movement FROM unnest(p_offers, p_movements) AS u (id, movement)
        ORDER BY u.id
    LOOP
        SELECT f.* INTO o FROM market.offer AS f WHERE f.id = asked.id FOR UPDATE;
        offer := o.id;
        IF EXISTS (SELECT 1 FROM market.benefit AS b
            WHERE b.offer_id = o.id AND b.source_movement = p_source) THEN
            -- A repeat tells a refusal again: it may not have arrived (MKT-072).
            SELECT CASE WHEN b.state = 'refused' THEN 'NOT_AVAILABLE' ELSE 'SAME' END
            INTO outcome FROM market.benefit AS b
            WHERE b.offer_id = o.id AND b.source_movement = p_source;
            RETURN NEXT;
            CONTINUE;
        END IF;
        CONTINUE WHEN o.id IS NULL OR o.benefit = 'coupon' OR o.movement_type <> p_type
            OR o.amount_currency <> p_currency OR p_amount < o.min_amount
            OR p_amount > coalesce(o.max_amount, p_amount)
            OR p_completed < o.starts_at OR p_completed >= o.ends_at
            OR (o.partner_id IS NOT NULL AND o.partner_id IS DISTINCT FROM paid_partner)
            OR (o.level IS NOT NULL AND o.level IS DISTINCT FROM p_level)
            OR (o.segment IS NOT NULL AND NOT coalesce(o.segment = ANY (p_segments), false))
            OR NOT o.tags <@ coalesce(p_tags, '{}');
        worth := CASE WHEN o.benefit = 'free_fee'
            -- What points have paid of this fee is not repaid a second time.
            THEN p_fee - coalesce((SELECT sum(r.value) FROM market.redemption AS r
                WHERE r.fee_movement = p_source AND r.target = 'fee'
                    AND r.state <> 'refused'), 0)::bigint
            WHEN o.value IS NOT NULL THEN o.value
            ELSE div(p_amount::numeric * o.share_ppm, 1000000)::bigint END;
        IF o.benefit <> 'free_fee' THEN
            worth := least(worth, coalesce(o.cap, worth));
        END IF;
        CONTINUE WHEN worth <= 0;
        SELECT count(*), coalesce(sum(b.value), 0) INTO mine_count, mine_sum
        FROM market.benefit AS b
        WHERE b.offer_id = o.id AND b.party_id = p_party
            AND b.state NOT IN ('cancelled', 'refused');
        room := least(o.budget - o.used - o.reserved, o.person_amount - mine_sum);
        said := 'GRANTED';
        row_state := 'pending';
        -- A free fee repays exactly the fee, so a cap below it grants nothing.
        IF o.state <> 'open' OR (o.partner_id IS NOT NULL AND NOT EXISTS (SELECT 1
                FROM market.partner AS p WHERE p.id = o.partner_id AND p.state = 'active'))
            OR mine_count >= o.person_count
            OR (o.benefit = 'free_fee' AND worth > coalesce(o.cap, worth))
            OR (worth > room AND NOT (o.part_allowed AND room > 0)) THEN
            said := 'NOT_AVAILABLE';
            row_state := 'refused';
            worth := 0;
        ELSE
            worth := least(worth, room);
        END IF;
        room := market.left_of(worth, p_source, p_amount);
        IF row_state = 'pending' AND room = 0 THEN
            said := 'CANCELLED';
            row_state := 'cancelled';
        END IF;
        INSERT INTO market.benefit (offer_id, source_movement, party_id, source_amount,
            source_currency, original, value, state, due_at, reward_movement)
        VALUES (o.id, p_source, p_party, p_amount, p_currency, worth,
            CASE WHEN row_state = 'pending' THEN room ELSE 0 END, row_state,
            date_trunc('milliseconds', transaction_timestamp())
                + make_interval(days => o.hold_days), asked.movement);
        IF row_state = 'pending' THEN
            UPDATE market.offer AS f SET reserved = f.reserved + room WHERE f.id = o.id;
        END IF;
        outcome := said;
        RETURN NEXT;
    END LOOP;
END;
$$;

-- Points leave the open lots, oldest first; what is already spent becomes debt (MKT-084).
CREATE FUNCTION market.take_points(p_party text, p_currency text, p_points bigint,
    p_movement text) RETURNS bigint
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    lot market.points_lot;
    rest bigint := p_points;
    part bigint;
BEGIN
    PERFORM pg_advisory_xact_lock(7386, hashtext(p_party));
    FOR lot IN SELECT l.* FROM market.points_lot AS l
        WHERE l.party_id = p_party AND l.state = 'open' AND l.currency = p_currency
        ORDER BY l.expires_at, l.id FOR UPDATE
    LOOP
        EXIT WHEN rest = 0;
        part := least(lot.remaining, rest);
        UPDATE market.points_lot AS l SET remaining = l.remaining - part,
            state = CASE WHEN l.remaining = part THEN 'used' ELSE 'open' END
        WHERE l.id = lot.id;
        rest := rest - part;
    END LOOP;
    IF p_points > rest THEN
        INSERT INTO market.points_take (movement_id, party_id, currency, points, state)
        VALUES (p_movement, p_party, p_currency, p_points - rest, 'asked');
    END IF;
    IF rest > 0 THEN
        INSERT INTO market.points_account AS a (party_id, debt) VALUES (p_party, rest)
        ON CONFLICT (party_id) DO UPDATE SET debt = a.debt + excluded.debt;
    END IF;
    IF p_points > 0 THEN
        INSERT INTO market.points_entry (party_id, kind, points)
        VALUES (p_party, 'deducted', p_points);
    END IF;
    RETURN p_points - rest;
END;
$$;

-- A refund, reversal or return of a source (MKT-074, MKT-084). Answers SAME or LINKED.
CREATE FUNCTION market.link_source(p_source text, p_link text, p_amount bigint,
    p_currency text, p_take text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    b market.benefit;
    o market.offer;
    v_first text;
    now_value bigint;
    mine_count bigint;
    mine_sum bigint;
    points bigint := 0;
    points_of text;
    points_in text;
BEGIN
    -- The later movement first, then the earlier ones: links of one chain wait in line.
    PERFORM pg_advisory_xact_lock(7385, hashtext(p_link));
    PERFORM pg_advisory_xact_lock(7385, hashtext(p_source));
    IF EXISTS (SELECT 1 FROM market.source_link AS l WHERE l.link_movement = p_link) THEN
        RETURN 'SAME';
    END IF;
    v_first := market.chain_start(p_source);
    IF EXISTS (SELECT 1 FROM market.source_link AS l WHERE l.link_movement = v_first) THEN
        RAISE EXCEPTION 'a chain of links that is too long' USING ERRCODE = 'WC003';
    END IF;
    PERFORM pg_advisory_xact_lock(7385, hashtext(v_first));
    INSERT INTO market.source_link (link_movement, source_movement, currency, amount)
    VALUES (p_link, p_source, p_currency, p_amount);
    FOR b IN SELECT x.* FROM market.benefit AS x
        WHERE x.source_movement = v_first ORDER BY x.offer_id
    LOOP
        SELECT f.* INTO o FROM market.offer AS f WHERE f.id = b.offer_id FOR UPDATE;
        SELECT x.* INTO b FROM market.benefit AS x
        WHERE x.offer_id = b.offer_id AND x.source_movement = v_first FOR UPDATE;
        IF b.source_currency <> p_currency THEN
            RAISE EXCEPTION 'a refund of another currency' USING ERRCODE = 'WC003';
        END IF;
        now_value := market.left_of(b.original, v_first, b.source_amount);
        -- A reward of a referral that was cancelled stays so: both sides or neither.
        IF b.state = 'pending' OR (b.state = 'cancelled' AND b.value = 0 AND NOT EXISTS (
                SELECT 1 FROM market.referral AS r WHERE r.reward_referrer = b.reward_movement
                    OR r.reward_referee = b.reward_movement)) THEN
            -- A refund that was itself given back returns what it took, as far as the
            -- budget and the limits of the person still have room.
            IF now_value > b.value THEN
                SELECT count(*), coalesce(sum(x.value), 0) INTO mine_count, mine_sum
                FROM market.benefit AS x
                WHERE x.offer_id = b.offer_id AND x.party_id = b.party_id
                    AND x.state NOT IN ('cancelled', 'refused');
                now_value := b.value + greatest(least(now_value - b.value,
                    o.budget - o.used - o.reserved, o.person_amount - mine_sum), 0);
                IF b.state = 'cancelled' AND mine_count >= o.person_count THEN
                    now_value := 0;
                END IF;
            END IF;
            CONTINUE WHEN now_value = b.value;
            UPDATE market.offer AS f SET reserved = f.reserved + (now_value - b.value)
            WHERE f.id = o.id;
            UPDATE market.benefit AS x SET value = now_value,
                state = CASE WHEN now_value = 0 THEN 'cancelled' ELSE 'pending' END
            WHERE x.offer_id = b.offer_id AND x.source_movement = v_first;
        ELSIF b.state = 'paying' AND o.benefit <> 'points' THEN
            -- Noted at once; the amount that is on its way does not change.
            UPDATE market.benefit AS x SET owed_back = greatest(b.value - now_value, 0)
            WHERE x.offer_id = b.offer_id AND x.source_movement = v_first;
        ELSIF b.state = 'paid' AND o.benefit = 'points' AND now_value < b.value THEN
            UPDATE market.benefit AS x SET value = now_value,
                debt_taken = least(x.debt_taken, now_value),
                owed_back = least(x.owed_back, now_value)
            WHERE x.offer_id = b.offer_id AND x.source_movement = v_first;
            points := points + b.value - now_value;
            points_of := b.party_id;
            points_in := o.currency;
        END IF;
    END LOOP;
    IF points > 0 THEN
        PERFORM market.take_points(points_of, points_in, points, p_take);
    END IF;
    RETURN 'LINKED';
END;
$$;

-- What must be asked of `movement` now: benefits whose hold has ended and those that have no
-- answer yet. The debt of points is taken once, when the benefit is first sent (MKT-084).
CREATE FUNCTION market.start_rewards(p_limit bigint)
RETURNS TABLE (movement text, benefit text, party text, shop text, currency text, amount bigint)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    b market.benefit;
    o market.offer;
    owed bigint;
BEGIN
    FOR b IN SELECT x.* FROM market.benefit AS x
        WHERE x.state = 'paying'
            OR (x.state = 'pending' AND x.due_at <= transaction_timestamp())
        -- Longest untried first, so that rows without an answer never keep others out.
        ORDER BY x.tried_at NULLS FIRST, x.due_at, x.reward_movement
        LIMIT p_limit FOR UPDATE SKIP LOCKED
    LOOP
        SELECT f.* INTO o FROM market.offer AS f WHERE f.id = b.offer_id;
        UPDATE market.benefit AS x SET tried_at = clock_timestamp()
        WHERE x.offer_id = b.offer_id AND x.source_movement = b.source_movement;
        IF b.state = 'pending' THEN
            owed := 0;
            IF o.benefit = 'points' THEN
                PERFORM pg_advisory_xact_lock(7386, hashtext(b.party_id));
                SELECT least(a.debt, b.value) INTO owed FROM market.points_account AS a
                WHERE a.party_id = b.party_id;
                owed := coalesce(owed, 0);
                UPDATE market.points_account AS a SET debt = a.debt - owed
                WHERE a.party_id = b.party_id;
                IF owed > 0 THEN
                    INSERT INTO market.points_entry (party_id, kind, points)
                    VALUES (b.party_id, 'deducted', owed);
                END IF;
            END IF;
            UPDATE market.benefit AS x SET state = 'paying', debt_taken = owed
            WHERE x.offer_id = b.offer_id AND x.source_movement = b.source_movement;
            b.debt_taken := owed;
        END IF;
        movement := b.reward_movement;
        benefit := o.benefit;
        party := b.party_id;
        shop := b.shop_id;
        currency := o.currency;
        amount := b.value - b.debt_taken;
        RETURN NEXT;
    END LOOP;
END;
$$;

-- What `movement` has decided about a benefit. A repeat and an unknown movement answer no
-- row. The budget is freed only here, by the known end.
CREATE FUNCTION market.finish_reward(p_movement text, p_done boolean, p_lifetime integer,
    p_take text)
RETURNS TABLE (party text, offer text, benefit text, currency text, value bigint,
    points bigint, to_shop boolean, owed bigint)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
DECLARE
    b market.benefit;
    o market.offer;
    now_value bigint;
BEGIN
    IF p_done IS NULL THEN
        RAISE EXCEPTION 'an unknown answer decides nothing' USING ERRCODE = 'WC003';
    END IF;
    SELECT x.* INTO b FROM market.benefit AS x WHERE x.reward_movement = p_movement;
    IF b.offer_id IS NULL THEN
        RETURN;
    END IF;
    PERFORM pg_advisory_xact_lock(7385, hashtext(b.source_movement));
    SELECT f.* INTO o FROM market.offer AS f WHERE f.id = b.offer_id FOR UPDATE;
    SELECT x.* INTO b FROM market.benefit AS x WHERE x.reward_movement = p_movement FOR UPDATE;
    IF b.state <> 'paying' THEN
        RETURN;
    END IF;
    IF p_done THEN
        -- Money that was refunded while it was on its way is taken back by staff.
        owed := CASE WHEN o.benefit = 'points' THEN 0 ELSE greatest(b.value
            - market.left_of(b.original, b.source_movement, b.source_amount), 0) END;
        UPDATE market.benefit AS x SET state = 'paid', owed_back = owed
        WHERE x.reward_movement = p_movement;
        UPDATE market.offer AS f SET used = f.used + b.value, reserved = f.reserved - b.value,
            state = CASE WHEN f.used + b.value = f.budget THEN 'ended' ELSE f.state END
        WHERE f.id = o.id;
        points := 0;
        IF o.benefit = 'points' THEN
            PERFORM pg_advisory_xact_lock(7386, hashtext(b.party_id));
            points := b.value - b.debt_taken;
            IF points > 0 THEN
                INSERT INTO market.points_lot (id, party_id, currency, earned, remaining, state,
                    expires_at)
                VALUES (p_movement, b.party_id, o.currency, points, points, 'open',
                    date_trunc('milliseconds', transaction_timestamp())
                        + make_interval(days => p_lifetime));
                INSERT INTO market.points_entry (party_id, kind, points)
                VALUES (b.party_id, 'earned', points);
            END IF;
            -- A refund that came while the answer was open.
            now_value := market.left_of(b.original, b.source_movement, b.source_amount);
            IF now_value < b.value THEN
                UPDATE market.benefit AS x SET value = now_value,
                    debt_taken = least(x.debt_taken, now_value)
                WHERE x.reward_movement = p_movement;
                PERFORM market.take_points(b.party_id, o.currency, b.value - now_value, p_take);
            END IF;
        END IF;
    ELSE
        UPDATE market.offer AS f SET reserved = f.reserved - b.value WHERE f.id = o.id;
        IF b.debt_taken > 0 THEN
            UPDATE market.points_account AS a SET debt = a.debt + b.debt_taken
            WHERE a.party_id = b.party_id;
            INSERT INTO market.points_entry (party_id, kind, points)
            VALUES (b.party_id, 'restored', b.debt_taken);
        END IF;
        UPDATE market.benefit AS x SET state = 'cancelled', debt_taken = 0, owed_back = 0
        WHERE x.reward_movement = p_movement;
        points := 0;
        owed := 0;
    END IF;
    party := b.party_id;
    offer := b.offer_id;
    benefit := o.benefit;
    currency := o.currency;
    value := b.value;
    to_shop := b.shop_id IS NOT NULL;
    RETURN NEXT;
END;
$$;

CREATE FUNCTION market.finish_take(p_movement text, p_done boolean) RETURNS void
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF p_done IS NULL THEN
        RAISE EXCEPTION 'an unknown answer decides nothing' USING ERRCODE = 'WC003';
    END IF;
    UPDATE market.points_take AS t
    SET state = CASE WHEN p_done THEN 'done' ELSE 'refused' END
    WHERE t.movement_id = p_movement AND t.state = 'asked';
END;
$$;

GRANT EXECUTE ON FUNCTION market.offer_now(text, timestamptz, timestamptz, text)
    TO market_write, market_read;
GRANT EXECUTE ON FUNCTION
    market.put_offer(boolean, text, text, text, jsonb, text, text),
    market.pause_offer(text, text, text),
    market.grant_benefits(text[], text[], text, text, text, bigint, text, bigint, timestamptz,
        text, text[], text[]),
    market.link_source(text, text, bigint, text, text),
    market.start_rewards(bigint),
    market.finish_reward(text, boolean, integer, text),
    market.finish_take(text, boolean)
    TO market_write;
