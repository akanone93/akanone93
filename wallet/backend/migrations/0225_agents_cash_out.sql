-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Cash-out and the hand-over of cash across the counter (AGT-060..068).

ALTER TABLE agents.cash_service
    ADD COLUMN handover text CHECK (handover IN ('not_due', 'awaiting', 'handed_over',
        'disputed', 'unconfirmed', 'resolved')),
    ADD COLUMN handover_due timestamptz,
    ADD COLUMN handed_at timestamptz,
    ADD COLUMN handed_by text,
    ADD COLUMN reviewed boolean NOT NULL DEFAULT false,
    ADD COLUMN decided_by text[],
    ADD COLUMN cash_given boolean,
    ADD CHECK ((kind = 'cash_out') = (handover IS NOT NULL)),
    ADD CHECK (handover IN ('not_due') OR handover IS NULL OR state = 'completed'),
    ADD CHECK (handover IS DISTINCT FROM 'resolved' OR (cardinality(decided_by) = 2
        AND decided_by[1] <> decided_by[2] AND cash_given IS NOT NULL));

CREATE FUNCTION agents.guard_handover() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'prepared' THEN
            RAISE EXCEPTION 'a service begins prepared' USING ERRCODE = 'WC003';
        END IF;
        NEW.handover := CASE WHEN NEW.kind = 'cash_out' THEN 'not_due' END;
    ELSIF NEW.handover IS DISTINCT FROM OLD.handover AND (OLD.handover, NEW.handover) NOT IN (
        ('not_due', 'awaiting'), ('awaiting', 'handed_over'), ('awaiting', 'disputed'),
        ('awaiting', 'unconfirmed'), ('unconfirmed', 'handed_over'),
        ('unconfirmed', 'disputed'), ('disputed', 'resolved'))
        OR (OLD.handover IN ('handed_over', 'resolved') AND (
            NEW.handed_by IS DISTINCT FROM OLD.handed_by
            OR NEW.cash_given IS DISTINCT FROM OLD.cash_given
            OR NEW.decided_by IS DISTINCT FROM OLD.decided_by)) THEN
        RAISE EXCEPTION 'this change of a hand-over is not allowed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_handover BEFORE INSERT OR UPDATE ON agents.cash_service
    FOR EACH ROW EXECUTE FUNCTION agents.guard_handover();

-- How `movement` ended a service, and for a cash-out the start of the hand-over.
CREATE FUNCTION agents.movement_ended(p_quote text, p_movement text, p_completed boolean,
    p_now timestamptz, p_timeout bigint) RETURNS boolean
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held agents.cash_service;
    due timestamptz := p_now + make_interval(secs => p_timeout);
BEGIN
    IF NOT agents.service_ended(p_quote, p_movement, p_completed, p_now) THEN
        RETURN false;
    END IF;
    SELECT s.* INTO held FROM agents.cash_service AS s WHERE s.quote_id = p_quote;
    IF p_completed AND held.kind = 'cash_out' THEN
        UPDATE agents.cash_service SET handover = 'awaiting', handover_due = due
        WHERE quote_id = p_quote;
        PERFORM agents.errand('paid', p_quote, held.agent_id, p_now);
        IF held.actor_id IS NOT NULL THEN
            PERFORM agents.errand('paid', p_quote, held.actor_id, p_now);
        END IF;
        PERFORM agents.errand('handover_due', p_quote, '', due);
    END IF;
    RETURN true;
END $$;

CREATE FUNCTION agents.confirm_handover(p_movement text, p_outlet text, p_actor text,
    p_identity boolean, p_own boolean, p_own_limit bigint, p_now timestamptz, p_offset bigint)
RETURNS text LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    today date := agents.local_date(p_now, p_offset);
    held agents.cash_service;
    helper agents.assistant;
    drawer uuid;
    used bigint;
BEGIN
    PERFORM pg_advisory_xact_lock(7324, hashtext(p_outlet));
    SELECT s.* INTO held FROM agents.cash_service AS s
    WHERE s.movement_id = p_movement AND s.outlet_id = p_outlet AND s.kind = 'cash_out'
    FOR UPDATE;
    IF held.quote_id IS NULL OR held.state <> 'completed'
        OR held.handover NOT IN ('awaiting', 'unconfirmed') THEN
        RETURN 'WLT-2061';
    END IF;
    SELECT s.shift_id INTO drawer FROM agents.shift AS s
    WHERE s.party_id = p_actor AND s.outlet_id = p_outlet AND s.closed_at IS NULL FOR UPDATE;
    IF drawer IS NULL THEN
        RETURN 'WLT-2063';
    ELSIF NOT agents.on_duty(p_outlet, p_actor, p_now, p_offset) THEN
        RETURN 'WLT-2062';
    ELSIF (p_own OR p_actor = held.customer_id) AND held.amount_minor > p_own_limit THEN
        RETURN 'WLT-2060';
    ELSIF held.identity_needed AND NOT p_identity THEN
        RETURN 'IDENTITY';
    END IF;
    IF p_actor <> held.agent_id THEN
        SELECT a.* INTO helper FROM agents.assistant AS a
        WHERE a.outlet_id = p_outlet AND a.party_id = p_actor AND a.active;
        SELECT coalesce(sum(s.amount_minor), 0) INTO used FROM agents.cash_service AS s
        WHERE s.outlet_id = p_outlet AND s.business_date = today AND s.state <> 'failed'
            AND s.quote_id <> held.quote_id AND coalesce(s.handed_by, s.actor_id) = p_actor;
        IF helper.party_id IS NULL OR helper.currency <> held.currency
            OR held.amount_minor > helper.limit_per_service
            OR held.amount_minor > helper.limit_per_day - used THEN
            RETURN 'WLT-2062';
        END IF;
    END IF;
    UPDATE agents.cash_service SET handover = 'handed_over', handed_at = p_now,
        handed_by = p_actor WHERE quote_id = held.quote_id;
    INSERT INTO agents.cash_entry (shift_id, outlet_id, kind, amount_minor, movement_id)
    VALUES (drawer, p_outlet, 'service_out', -held.amount_minor, p_movement);
    RETURN 'OK';
END $$;

CREATE FUNCTION agents.report_no_cash(p_movement text, p_customer text, p_now timestamptz)
RETURNS text LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held agents.cash_service;
BEGIN
    SELECT s.* INTO held FROM agents.cash_service AS s
    WHERE s.movement_id = p_movement AND s.customer_id = p_customer AND s.kind = 'cash_out'
    FOR UPDATE;
    IF held.quote_id IS NULL THEN
        RETURN 'NOT_FOUND';
    ELSIF held.handover NOT IN ('awaiting', 'unconfirmed') THEN
        RETURN 'CHANGED';
    END IF;
    UPDATE agents.cash_service SET handover = 'disputed', reviewed = true
    WHERE quote_id = held.quote_id;
    PERFORM agents.errand('review', held.quote_id, '', p_now);
    PERFORM agents.errand('disputed', held.quote_id, held.agent_id, p_now);
    RETURN 'OK';
END $$;

CREATE FUNCTION agents.handover_overdue(p_quote text, p_now timestamptz, p_answer bigint)
RETURNS boolean LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held agents.cash_service;
BEGIN
    UPDATE agents.cash_service SET handover = 'unconfirmed'
    WHERE quote_id = p_quote AND handover = 'awaiting' RETURNING * INTO held;
    IF held.quote_id IS NULL THEN
        RETURN false;
    END IF;
    PERFORM agents.errand('ask', p_quote, held.customer_id, p_now);
    PERFORM agents.errand('ask', p_quote, held.agent_id, p_now);
    PERFORM agents.errand('handover_unanswered', p_quote, '',
        p_now + make_interval(secs => p_answer));
    RETURN true;
END $$;

-- Gives the movement and the outlet once, where nobody has answered.
CREATE FUNCTION agents.handover_unanswered(p_quote text, p_now timestamptz,
    OUT movement text, OUT outlet text)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE agents.cash_service SET reviewed = true
    WHERE quote_id = p_quote AND handover = 'unconfirmed' AND NOT reviewed
    RETURNING movement_id, outlet_id INTO movement, outlet;
    IF movement IS NOT NULL THEN
        PERFORM agents.errand('review', p_quote, '', p_now);
    END IF;
END $$;

-- Two persons of the staff decide; no money moves (AGT-067).
CREATE FUNCTION agents.decide_handover(p_movement text, p_given boolean, p_staff text,
    p_now timestamptz) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held agents.cash_service;
BEGIN
    SELECT s.* INTO held FROM agents.cash_service AS s
    WHERE s.movement_id = p_movement AND s.kind = 'cash_out' FOR UPDATE;
    IF held.quote_id IS NULL THEN
        RETURN 'NOT_FOUND';
    ELSIF held.handover = 'unconfirmed' AND held.reviewed THEN
        UPDATE agents.cash_service SET handover = 'disputed' WHERE quote_id = held.quote_id;
    ELSIF held.handover <> 'disputed' THEN
        RETURN 'CHANGED';
    END IF;
    UPDATE agents.cash_service SET handover = 'resolved', cash_given = p_given,
        decided_by = string_to_array(p_staff, ',') WHERE quote_id = held.quote_id;
    IF p_given THEN
        INSERT INTO agents.cash_entry (shift_id, outlet_id, kind, amount_minor, movement_id)
        VALUES (NULL, held.outlet_id, 'service_out', -held.amount_minor, p_movement);
    END IF;
    PERFORM agents.errand('resolved', held.quote_id, held.customer_id, p_now);
    PERFORM agents.errand('resolved', held.quote_id, held.agent_id, p_now);
    RETURN 'OK';
END $$;

CREATE FUNCTION agents.handover_json(p_movement text) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('movementId', s.movement_id,
        'outletId', s.outlet_id, 'state', 'AGENT_HANDOVER_STATE_' || upper(s.handover),
        'location', o.location, 'dueAt', agents.moment(s.handover_due),
        'handedOverAt', agents.moment(s.handed_at)))::text
    FROM agents.cash_service AS s JOIN agents.outlet AS o ON o.outlet_id = s.outlet_id
    WHERE s.movement_id = p_movement AND s.kind = 'cash_out' AND s.state = 'completed';
$$;

GRANT EXECUTE ON FUNCTION agents.movement_ended(text, text, boolean, timestamptz, bigint),
    agents.confirm_handover(text, text, text, boolean, boolean, bigint, timestamptz, bigint),
    agents.report_no_cash(text, text, timestamptz),
    agents.handover_overdue(text, timestamptz, bigint),
    agents.handover_unanswered(text, timestamptz),
    agents.decide_handover(text, boolean, text, timestamptz)
    TO agents_write;
GRANT EXECUTE ON FUNCTION agents.handover_json(text) TO agents_read, agents_write;
