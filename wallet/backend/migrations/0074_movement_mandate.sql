-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Mandates (MOV-053, MOV-055, MOV-057). What a person confirmed never changes; only the state
-- goes forward. Each execution is a row that a trigger checks against the mandate under its
-- lock, so that two payments at once, a payment after the end and a payment above what was
-- confirmed are refused for every role.

CREATE TABLE movement.mandate (
    id uuid PRIMARY KEY,
    party text NOT NULL CHECK (party ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    owner text NOT NULL
        CHECK (owner IN ('transfers', 'payments', 'savings', 'lending', 'marketplace')),
    destination uuid NOT NULL,
    destination_party text NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    most bigint NOT NULL CHECK (most > 0),
    rhythm text NOT NULL CHECK (rhythm IN
        ('once', 'daily', 'weekly', 'biweekly', 'monthly', 'yearly', 'any')),
    executions integer CHECK (executions > 0),
    last_day date,
    content_hash bytea NOT NULL CHECK (octet_length(content_hash) = 32),
    approval_id uuid NOT NULL UNIQUE,
    replaces uuid REFERENCES movement.mandate (id),
    state text NOT NULL CHECK (state IN ('waiting', 'active', 'ended')),
    last_execution integer NOT NULL DEFAULT 0,
    guard_ended boolean NOT NULL DEFAULT false,
    created_ms bigint NOT NULL,
    etag bigint NOT NULL DEFAULT 1,
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.mandate', 'state');
CREATE INDEX mandate_untold ON movement.mandate (id) WHERE state = 'ended' AND NOT guard_ended;

-- The mandate and execution that a quote was made for.
CREATE TABLE movement.quote_mandate (
    quote_id uuid PRIMARY KEY REFERENCES movement.quote (id),
    mandate_id uuid NOT NULL REFERENCES movement.mandate (id),
    execution integer NOT NULL CHECK (execution > 0),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.quote_mandate', 'history');

CREATE TABLE movement.mandate_use (
    mandate_id uuid NOT NULL REFERENCES movement.mandate (id),
    execution integer NOT NULL CHECK (execution > 0),
    movement_id uuid NOT NULL UNIQUE REFERENCES movement.movement (id),
    amount bigint NOT NULL CHECK (amount > 0),
    used_ms bigint NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (mandate_id, execution)
);
SELECT kit.keep('movement.mandate_use', 'history');
CREATE INDEX mandate_use_time ON movement.mandate_use (mandate_id, used_ms);

ALTER TABLE movement.quote DROP CONSTRAINT quote_channel_check;
ALTER TABLE movement.quote ADD CONSTRAINT quote_channel_check
    CHECK (channel IN ('app', 'system'));

CREATE FUNCTION movement.guard_mandate() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    free text[] := '{state,last_execution,guard_ended,etag,cause_id}';
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'waiting' OR NEW.last_execution <> 0 THEN
            RAISE EXCEPTION 'a mandate begins as waiting' USING ERRCODE = 'check_violation';
        END IF;
    ELSIF to_jsonb(NEW) - free IS DISTINCT FROM to_jsonb(OLD) - free
        OR NEW.last_execution < OLD.last_execution
        OR (OLD.guard_ended AND NOT NEW.guard_ended)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN
            (('waiting', 'active'), ('waiting', 'ended'), ('active', 'ended')))
    THEN
        RAISE EXCEPTION 'this of a mandate does not change' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER a_guard BEFORE INSERT OR UPDATE ON movement.mandate
    FOR EACH ROW EXECUTE FUNCTION movement.guard_mandate();
ALTER TABLE movement.mandate ENABLE ALWAYS TRIGGER a_guard;

-- Days are counted in UTC. A period is the shortest that its rhythm can have.
CREATE FUNCTION movement.guard_use() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d movement.mandate%ROWTYPE;
    m movement.movement%ROWTYPE;
    period bigint;
BEGIN
    SELECT * INTO d FROM movement.mandate WHERE id = NEW.mandate_id FOR UPDATE;
    SELECT * INTO m FROM movement.movement WHERE id = NEW.movement_id;
    period := CASE d.rhythm WHEN 'daily' THEN 86400000 WHEN 'weekly' THEN 604800000
        WHEN 'biweekly' THEN 1209600000 WHEN 'monthly' THEN 2419200000
        WHEN 'yearly' THEN 31536000000 END;
    IF d.state IS DISTINCT FROM 'active' OR NEW.amount > d.most
        OR (NEW.amount, m.currency, m.party, m.destination)
            IS DISTINCT FROM (m.amount, d.currency, d.party, d.destination)
        OR NEW.execution > d.executions
        OR (to_timestamp(NEW.used_ms / 1000) AT TIME ZONE 'UTC')::date > d.last_day
        OR NOT EXISTS (SELECT FROM movement.quote_mandate AS l WHERE l.quote_id = m.quote_id
            AND l.mandate_id = d.id AND l.execution = NEW.execution)
        OR EXISTS (SELECT FROM movement.mandate_use AS u WHERE u.mandate_id = d.id
            AND (d.rhythm = 'once' OR u.used_ms > NEW.used_ms - period))
    THEN
        RAISE EXCEPTION 'the mandate does not allow it' USING ERRCODE = 'check_violation';
    END IF;
    UPDATE movement.mandate SET last_execution = greatest(last_execution, NEW.execution),
        etag = etag + 1 WHERE id = d.id;
    RETURN NEW;
END;
$$;
CREATE TRIGGER a_guard BEFORE INSERT ON movement.mandate_use
    FOR EACH ROW EXECUTE FUNCTION movement.guard_use();
ALTER TABLE movement.mandate_use ENABLE ALWAYS TRIGGER a_guard;

CREATE FUNCTION movement.guard_execution() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF EXISTS (SELECT FROM movement.mandate AS d WHERE d.approval_id = NEW.approval_id)
        THEN
            RAISE EXCEPTION 'the approval is used' USING ERRCODE = 'check_violation';
        END IF;
    ELSIF NEW.state = 'authorised' AND OLD.state <> 'authorised'
        AND EXISTS (SELECT FROM movement.quote_mandate AS l WHERE l.quote_id = NEW.quote_id)
        AND NOT EXISTS (SELECT FROM movement.mandate_use AS u WHERE u.movement_id = NEW.id)
    THEN
        RAISE EXCEPTION 'the execution is not counted' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER c_mandate BEFORE INSERT OR UPDATE ON movement.movement
    FOR EACH ROW EXECUTE FUNCTION movement.guard_execution();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER c_mandate;

-- p_ids: mandate, destination, approval, replaced. p_texts: party, owner, party of the
-- destination, currency, rhythm, last day. Outcomes: stored, known, reused, approval, replaces.
CREATE FUNCTION movement.put_mandate(
    p_ids uuid[], p_texts text[], p_most bigint, p_executions integer, p_hash bytea,
    p_now bigint)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d movement.mandate%ROWTYPE;
BEGIN
    PERFORM pg_advisory_xact_lock(hashtextextended('movement.mandate:' || p_ids[1]::text, 0));
    SELECT * INTO d FROM movement.mandate AS x WHERE x.id = p_ids[1];
    IF FOUND THEN
        RETURN CASE WHEN (d.party, d.owner, d.destination, d.currency, d.most, d.rhythm,
                d.executions, d.last_day, d.content_hash)
            IS NOT DISTINCT FROM (p_texts[1], p_texts[2], p_ids[2], p_texts[4], p_most,
                p_texts[5], p_executions, p_texts[6]::date, p_hash)
            THEN 'known' ELSE 'reused' END;
    END IF;
    IF EXISTS (SELECT FROM movement.movement AS m WHERE m.approval_id = p_ids[3])
        OR EXISTS (SELECT FROM movement.approval AS a WHERE a.approval_id = p_ids[3])
        OR EXISTS (SELECT FROM movement.mandate AS x WHERE x.approval_id = p_ids[3])
    THEN
        RETURN 'approval';
    END IF;
    IF p_ids[4] IS NOT NULL AND NOT EXISTS (SELECT FROM movement.mandate AS x
        WHERE x.id = p_ids[4] AND x.party = p_texts[1] AND x.owner = p_texts[2]
            AND x.state <> 'ended')
    THEN
        RETURN 'replaces';
    END IF;
    INSERT INTO movement.mandate (id, party, owner, destination, destination_party, currency,
        most, rhythm, executions, last_day, content_hash, approval_id, replaces, state,
        created_ms)
    VALUES (p_ids[1], p_texts[1], p_texts[2], p_ids[2], p_texts[3], p_texts[4], p_most,
        p_texts[5], p_executions, p_texts[6]::date, p_hash, p_ids[3], p_ids[4], 'waiting',
        p_now);
    RETURN 'stored';
END;
$$;

-- False if it was not waiting. The mandate that it replaces ends with it.
CREATE FUNCTION movement.activate_mandate(p_id uuid, OUT activated boolean, OUT ended uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    former uuid;
BEGIN
    UPDATE movement.mandate SET state = 'active', etag = etag + 1
        WHERE id = p_id AND state = 'waiting' RETURNING replaces INTO former;
    activated := FOUND;
    IF former IS NOT NULL THEN
        UPDATE movement.mandate SET state = 'ended', etag = etag + 1
            WHERE id = former AND state <> 'ended' RETURNING id INTO ended;
    END IF;
END;
$$;

CREATE FUNCTION movement.end_mandate(p_id uuid)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE movement.mandate SET state = 'ended', etag = etag + 1
        WHERE id = p_id AND state <> 'ended';
    RETURN FOUND;
END;
$$;

CREATE FUNCTION movement.told_mandate(p_id uuid)
RETURNS void LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE movement.mandate SET guard_ended = true, etag = etag + 1
        WHERE id = p_id AND state = 'ended' AND NOT guard_ended;
$$;

CREATE FUNCTION movement.bind_mandate(p_quote uuid, p_mandate uuid, p_execution integer)
RETURNS void LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO movement.quote_mandate (quote_id, mandate_id, execution)
    SELECT q.id, p_mandate, p_execution FROM movement.quote AS q
        WHERE q.id = p_quote AND q.channel = 'system';
$$;

-- Counts the execution of a movement that has a mandate; false if the mandate does not allow
-- it. Nothing to count for any other movement.
CREATE FUNCTION movement.use_mandate(p_movement uuid, p_now bigint)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    BEGIN
        INSERT INTO movement.mandate_use (mandate_id, execution, movement_id, amount, used_ms)
        SELECT l.mandate_id, l.execution, m.id, m.amount, p_now
            FROM movement.movement AS m
            JOIN movement.quote_mandate AS l ON l.quote_id = m.quote_id
            WHERE m.id = p_movement;
    EXCEPTION WHEN check_violation OR unique_violation THEN
        RETURN false;
    END;
    RETURN true;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON movement.mandate, movement.quote_mandate, movement.mandate_use
    FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    movement.put_mandate(uuid[], text[], bigint, integer, bytea, bigint),
    movement.activate_mandate(uuid), movement.end_mandate(uuid), movement.told_mandate(uuid),
    movement.bind_mandate(uuid, uuid, integer), movement.use_mandate(uuid, bigint)
    TO movement_write;
