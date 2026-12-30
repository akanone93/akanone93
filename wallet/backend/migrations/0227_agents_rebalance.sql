-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Rebalancing requests between outlets (AGT-040..043). No money moves here.

CREATE TABLE agents.rebalance (
    cause_id uuid NOT NULL,
    request_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    outlet_id text NOT NULL REFERENCES agents.outlet,
    kind text NOT NULL CHECK (kind IN ('need_float', 'excess_cash', 'need_cash')),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    amount_minor bigint NOT NULL CHECK (amount_minor > 0),
    needed_by timestamptz NOT NULL,
    expires_at timestamptz NOT NULL,
    state text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'accepted', 'on_the_way',
        'done', 'cancelled', 'expired')),
    helper_outlet_id text REFERENCES agents.outlet,
    quote_id text UNIQUE,
    movement_id text UNIQUE CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    requester_confirmed boolean NOT NULL DEFAULT false,
    helper_confirmed boolean NOT NULL DEFAULT false,
    requester_cancels boolean NOT NULL DEFAULT false,
    helper_cancels boolean NOT NULL DEFAULT false,
    CHECK (helper_outlet_id IS DISTINCT FROM outlet_id),
    CHECK (state NOT IN ('accepted', 'on_the_way', 'done') OR helper_outlet_id IS NOT NULL),
    CHECK (state NOT IN ('cancelled', 'expired') OR movement_id IS NULL),
    CHECK (state <> 'done' OR (movement_id IS NOT NULL
        AND requester_confirmed AND helper_confirmed))
);
CREATE INDEX rebalance_open ON agents.rebalance (outlet_id)
    WHERE state IN ('open', 'accepted', 'on_the_way');
CREATE INDEX rebalance_expiry ON agents.rebalance (expires_at)
    WHERE state IN ('open', 'accepted', 'on_the_way');
SELECT kit.keep('agents.rebalance', 'state');

CREATE FUNCTION agents.guard_rebalance() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'open' THEN
            RAISE EXCEPTION 'a request begins open' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.outlet_id <> OLD.outlet_id OR NEW.kind <> OLD.kind
        OR NEW.amount_minor <> OLD.amount_minor OR NEW.currency <> OLD.currency
        OR OLD.state IN ('done', 'cancelled', 'expired')
        OR (OLD.movement_id IS NOT NULL AND NEW.movement_id IS DISTINCT FROM OLD.movement_id)
        OR (OLD.state <> 'open' AND NEW.state <> 'open'
            AND NEW.helper_outlet_id IS DISTINCT FROM OLD.helper_outlet_id)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('open', 'accepted'), ('accepted', 'open'), ('accepted', 'on_the_way'),
            ('accepted', 'done'), ('on_the_way', 'done'), ('open', 'cancelled'),
            ('accepted', 'cancelled'), ('open', 'expired'), ('accepted', 'expired'),
            ('on_the_way', 'cancelled'))) THEN
        RAISE EXCEPTION 'this change of a request is not allowed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_rebalance BEFORE INSERT OR UPDATE ON agents.rebalance
    FOR EACH ROW EXECUTE FUNCTION agents.guard_rebalance();

CREATE FUNCTION agents.rebalance_json(p_request uuid) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('request', jsonb_strip_nulls(jsonb_build_object(
        'requestId', r.request_id, 'outletId', r.outlet_id,
        'kind', 'AGENT_REQUEST_KIND_' || upper(r.kind),
        'amount', agents.money(r.currency, r.amount_minor),
        'neededBy', agents.moment(r.needed_by),
        'state', 'AGENT_REQUEST_STATE_' || upper(r.state),
        'helperId', r.helper_outlet_id, 'movementId', r.movement_id)))::text
    FROM agents.rebalance AS r WHERE r.request_id = p_request;
$$;

CREATE FUNCTION agents.request_float(p_outlet text, p_kind text, p_currency text,
    p_amount bigint, p_needed timestamptz, p_now timestamptz, p_lifetime bigint, p_max bigint,
    OUT outcome text, OUT answer text)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    made uuid;
BEGIN
    PERFORM pg_advisory_xact_lock(7327, hashtext(p_outlet));
    IF (SELECT count(*) FROM agents.rebalance AS r WHERE r.outlet_id = p_outlet
        AND r.state IN ('open', 'accepted', 'on_the_way')) >= p_max THEN
        outcome := 'WLT-2068';
    ELSIF p_needed <= p_now THEN
        outcome := 'NEEDED';
    ELSE
        INSERT INTO agents.rebalance (outlet_id, kind, currency, amount_minor, needed_by,
            expires_at)
        VALUES (p_outlet, p_kind, p_currency, p_amount, p_needed,
            least(p_needed, p_now + make_interval(secs => p_lifetime)))
        RETURNING request_id INTO made;
        outcome := 'OK';
        answer := agents.rebalance_json(made);
    END IF;
END $$;

-- One step of a request. `p_outlet` is the outlet at which the caller was found to act.
CREATE FUNCTION agents.rebalance_step(p_request uuid, p_outlet text, p_step text,
    p_now timestamptz, p_timeout bigint, OUT outcome text, OUT answer text)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held agents.rebalance;
    asks boolean;
    helps boolean;
BEGIN
    SELECT r.* INTO held FROM agents.rebalance AS r WHERE r.request_id = p_request FOR UPDATE;
    asks := held.outlet_id = p_outlet;
    helps := held.helper_outlet_id IS NOT DISTINCT FROM p_outlet;
    outcome := 'CHANGED';
    IF held.request_id IS NULL
        OR (p_step <> 'accept' AND NOT asks AND NOT helps) THEN
        outcome := 'NOT_FOUND';
    ELSIF p_step = 'accept' THEN
        IF asks THEN
            outcome := 'NOT_FOUND';
        ELSIF held.state <> 'open' OR held.expires_at <= p_now THEN
            outcome := 'WLT-2057';
        ELSE
            UPDATE agents.rebalance SET state = 'accepted', helper_outlet_id = p_outlet
            WHERE request_id = p_request;
            outcome := 'OK';
        END IF;
    ELSIF p_step = 'on_the_way' AND helps AND held.state = 'accepted' THEN
        UPDATE agents.rebalance SET state = 'on_the_way' WHERE request_id = p_request;
        outcome := 'OK';
    ELSIF p_step = 'withdraw' AND helps AND held.state = 'accepted' AND held.quote_id IS NULL
        AND NOT held.requester_confirmed AND NOT held.helper_confirmed THEN
        UPDATE agents.rebalance SET state = 'open', helper_outlet_id = NULL
        WHERE request_id = p_request;
        outcome := 'OK';
    ELSIF p_step = 'confirm' AND held.state IN ('accepted', 'on_the_way') THEN
        UPDATE agents.rebalance SET requester_confirmed = requester_confirmed OR asks,
            helper_confirmed = helper_confirmed OR helps,
            state = CASE WHEN movement_id IS NOT NULL AND (requester_confirmed OR asks)
                AND (helper_confirmed OR helps) THEN 'done' ELSE state END
        WHERE request_id = p_request;
        PERFORM agents.errand('rb_late', p_request::text, '',
            p_now + make_interval(secs => p_timeout));
        outcome := 'OK';
    ELSIF p_step = 'cancel' AND held.movement_id IS NULL THEN
        IF asks AND held.state IN ('open', 'accepted')
            AND NOT held.requester_confirmed AND NOT held.helper_confirmed THEN
            UPDATE agents.rebalance SET state = 'cancelled' WHERE request_id = p_request;
            PERFORM agents.errand('rb_ended', p_request::text, o.agent_id, p_now)
            FROM agents.outlet AS o WHERE o.outlet_id = held.helper_outlet_id;
            outcome := 'OK';
        ELSIF held.state = 'on_the_way' THEN
            UPDATE agents.rebalance SET requester_cancels = requester_cancels OR asks,
                helper_cancels = helper_cancels OR helps,
                state = CASE WHEN (requester_cancels OR asks) AND (helper_cancels OR helps)
                    THEN 'cancelled' ELSE state END
            WHERE request_id = p_request;
            outcome := 'OK';
        END IF;
    END IF;
    IF outcome = 'OK' THEN
        answer := agents.rebalance_json(p_request);
    END IF;
END $$;

-- The float transfer that the holder prepares for an accepted request (AGT-042).
CREATE FUNCTION agents.rebalance_quoted(p_from text, p_to text, p_amount bigint, p_quote text)
RETURNS bigint LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    WITH one AS (SELECT r.request_id FROM agents.rebalance AS r
        WHERE r.state IN ('accepted', 'on_the_way') AND r.movement_id IS NULL
            AND r.amount_minor = p_amount
            AND CASE WHEN r.kind = 'need_cash'
                THEN r.outlet_id = p_from AND r.helper_outlet_id = p_to
                ELSE r.helper_outlet_id = p_from AND r.outlet_id = p_to END
        ORDER BY r.expires_at LIMIT 1 FOR UPDATE),
    set AS (UPDATE agents.rebalance AS r SET quote_id = p_quote FROM one
        WHERE r.request_id = one.request_id RETURNING 1)
    SELECT count(*) FROM set;
$$;

CREATE FUNCTION agents.rebalance_moved(p_quote text, p_movement text) RETURNS bigint
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    WITH set AS (UPDATE agents.rebalance AS r SET movement_id = p_movement,
            state = CASE WHEN r.requester_confirmed AND r.helper_confirmed
                THEN 'done' ELSE r.state END
        WHERE r.quote_id = p_quote AND r.movement_id IS NULL
            AND r.state IN ('accepted', 'on_the_way') RETURNING 1)
    SELECT count(*) FROM set;
$$;

-- Ends what has expired or whose requester is suspended; no money moves (AGT-041).
CREATE FUNCTION agents.rebalance_end(p_now timestamptz, p_page bigint) RETURNS bigint
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS (SELECT r.request_id, r.helper_outlet_id,
            (a.state <> 'active' OR o.state = 'suspended') AS gone
        FROM agents.rebalance AS r
        JOIN agents.outlet AS o ON o.outlet_id = r.outlet_id
        JOIN agents.agent AS a ON a.row_id = o.agent_row
        WHERE r.state IN ('open', 'accepted', 'on_the_way') AND r.movement_id IS NULL
            AND (a.state <> 'active' OR o.state = 'suspended'
                OR (r.expires_at <= p_now AND r.state <> 'on_the_way'
                    AND NOT r.requester_confirmed AND NOT r.helper_confirmed))
        ORDER BY r.expires_at LIMIT p_page FOR UPDATE OF r SKIP LOCKED),
    ended AS (UPDATE agents.rebalance AS r
        SET state = CASE WHEN due.gone THEN 'cancelled' ELSE 'expired' END
        FROM due WHERE r.request_id = due.request_id
        RETURNING r.request_id, due.helper_outlet_id),
    told AS (SELECT agents.errand('rb_ended', e.request_id::text, o.agent_id, p_now)
        FROM ended AS e JOIN agents.outlet AS o ON o.outlet_id = e.helper_outlet_id)
    SELECT (SELECT count(*) FROM ended) + 0 * (SELECT count(*) FROM told);
$$;

-- Cash confirmed by one side and not finished: first both are asked, later staff (AGT-043).
CREATE FUNCTION agents.rebalance_late(p_request uuid, p_kind text, p_now timestamptz,
    p_answer bigint) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held agents.rebalance;
BEGIN
    SELECT r.* INTO held FROM agents.rebalance AS r WHERE r.request_id = p_request FOR UPDATE;
    IF held.state IS NULL OR held.state NOT IN ('accepted', 'on_the_way') THEN
        RETURN false;
    END IF;
    IF p_kind = 'rb_late' THEN
        PERFORM agents.errand('rb_ask', p_request::text, o.agent_id, p_now)
        FROM agents.outlet AS o
        WHERE o.outlet_id IN (held.outlet_id, held.helper_outlet_id);
        PERFORM agents.errand('rb_review', p_request::text, '',
            p_now + make_interval(secs => p_answer));
    END IF;
    RETURN true;
END $$;

GRANT EXECUTE ON FUNCTION agents.rebalance_json(uuid),
    agents.request_float(text, text, text, bigint, timestamptz, timestamptz, bigint, bigint),
    agents.rebalance_step(uuid, text, text, timestamptz, bigint),
    agents.rebalance_quoted(text, text, bigint, text), agents.rebalance_moved(text, text),
    agents.rebalance_end(timestamptz, bigint),
    agents.rebalance_late(uuid, text, timestamptz, bigint)
    TO agents_write;
