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
