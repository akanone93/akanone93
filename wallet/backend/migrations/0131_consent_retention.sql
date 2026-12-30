-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Legal holds, retention rules and retention runs (consent.md §2.5 to §2.7, §3.3, §3.4).

CREATE FUNCTION consent.categories() RETURNS text[]
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT ARRAY['identity_documents', 'movements', 'messages', 'call_notes', 'logs', 'cases',
        'marketing', 'location'];
$$;

CREATE TABLE consent.hold (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    subject_ref text NOT NULL CHECK (subject_ref ~ '^(pty|cas)_[0-9a-z]{26}$'),
    categories text[] NOT NULL CHECK (categories <@ consent.categories()),
    all_categories boolean NOT NULL,
    reason bytea NOT NULL,
    placed_by text NOT NULL CHECK (placed_by ~ '^stf_[0-9a-z]{26}$'),
    placed_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    review_on date NOT NULL,
    state text NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'lifted')),
    lifted_by text CHECK (lifted_by ~ '^stf_[0-9a-z]{26}$'),
    lift_second text CHECK (lift_second ~ '^stf_[0-9a-z]{26}$'),
    lift_reason bytea,
    lifted_at timestamptz,
    CHECK (all_categories = (cardinality(categories) = 0)),
    -- CNS-064: two different persons of the staff lift a hold.
    CHECK ((state = 'lifted') = (lifted_by IS NOT NULL AND lift_second IS NOT NULL
        AND lift_reason IS NOT NULL AND lifted_at IS NOT NULL)),
    CHECK (lift_second <> lifted_by)
);
CREATE INDEX hold_subject ON consent.hold (subject_ref) WHERE state = 'active';
-- The holds on cases; whom they concern only the module of the cases knows.
CREATE INDEX hold_cases ON consent.hold (id)
    WHERE state = 'active' AND left(subject_ref, 4) = 'cas_';
CREATE INDEX hold_list ON consent.hold (state, id);
CREATE INDEX hold_list_subject ON consent.hold (subject_ref, id);
SELECT kit.keep('consent.hold', 'state');

-- Placing and lifting wait for each other and for whoever is about to delete.
CREATE FUNCTION consent.guard_hold() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7390, 0);
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'active' OR NEW.review_on < current_date THEN
            RAISE EXCEPTION 'a hold begins active, with a review to come' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.state <> 'active' OR NEW.state <> 'lifted'
        OR (NEW.id, NEW.subject_ref, NEW.categories, NEW.all_categories, NEW.reason,
            NEW.placed_by, NEW.placed_at, NEW.review_on)
        IS DISTINCT FROM (OLD.id, OLD.subject_ref, OLD.categories, OLD.all_categories,
            OLD.reason, OLD.placed_by, OLD.placed_at, OLD.review_on) THEN
        RAISE EXCEPTION 'lifted is final and a hold keeps what it says' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON consent.hold
    FOR EACH ROW EXECUTE FUNCTION consent.guard_hold();

CREATE FUNCTION consent.hold_json(h consent.hold) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', h.id, 'subjectRef', h.subject_ref,
        'categories', to_jsonb(h.categories), 'allCategories', h.all_categories,
        'placedBy', h.placed_by, 'placedAt', consent.instant(h.placed_at),
        'reviewOn', to_char(h.review_on, 'YYYY-MM-DD'),
        'state', 'CONSENT_HOLD_STATE_' || upper(h.state)))::text;
$$;

-- CNS-063: whether an active hold on one of these subjects covers the category; with no
-- category, whether any active hold is on them.
CREATE FUNCTION consent.covered(p_subjects text[], p_category text) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT FROM consent.hold AS h WHERE h.subject_ref = ANY (p_subjects)
        AND h.state = 'active'
        AND (p_category IS NULL OR h.all_categories OR p_category = ANY (h.categories)));
$$;

-- The rules in force (§2.5). A missing part of a rule stops the job; a period below the legal
-- minimum is never stored (CNS-065).
CREATE TABLE consent.retention_rule (
    cause_id uuid NOT NULL,
    category text PRIMARY KEY CHECK (category = ANY (consent.categories())),
    period_days integer CHECK (period_days BETWEEN 0 AND 36525),
    start_event text CHECK (start_event ~ '^[a-z][a-z0-9_]{0,63}$'),
    action text CHECK (action IN ('delete', 'anonymise', 'erase_party')),
    law text CHECK (law ~ '^[a-z][a-z0-9_.]{0,63}$'),
    minimum_days integer NOT NULL DEFAULT 0 CHECK (minimum_days BETWEEN 0 AND 36525),
    CHECK (period_days IS NULL OR period_days >= minimum_days),
    CHECK (minimum_days = 0 OR law IS NOT NULL),
    CHECK (action IS NULL OR action = CASE category WHEN 'movements' THEN 'anonymise'
        WHEN 'identity_documents' THEN
            CASE WHEN action = 'erase_party' THEN 'erase_party' ELSE 'delete' END
        ELSE 'delete' END)
);
SELECT kit.keep('consent.retention_rule', 'state');

CREATE FUNCTION consent.rules_complete() RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT count(*) = cardinality(consent.categories()) FROM consent.retention_rule AS r
    WHERE r.period_days IS NOT NULL AND r.start_event IS NOT NULL AND r.action IS NOT NULL;
$$;

CREATE TABLE consent.run (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    day date NOT NULL,
    started_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    ended_at timestamptz,
    state text NOT NULL CHECK (state IN ('running', 'finished', 'finished_with_failures',
        'failed')),
    lease_until timestamptz,
    CHECK ((state = 'running') = (ended_at IS NULL))
);
CREATE UNIQUE INDEX run_running ON consent.run (state) WHERE state = 'running';
CREATE INDEX run_day ON consent.run (day);
SELECT kit.keep('consent.run', 'state');

CREATE TABLE consent.run_item (
    cause_id uuid NOT NULL,
    run_id uuid NOT NULL REFERENCES consent.run,
    category text NOT NULL CHECK (category = ANY (consent.categories())),
    module text NOT NULL CHECK (module ~ '^[a-z][a-z-]{0,39}$'),
    item_id text NOT NULL CHECK (item_id ~ '^[A-Za-z0-9_.:-]{1,100}$'),
    subjects text[] NOT NULL,
    outcome text NOT NULL CHECK (outcome IN ('pending', 'done', 'held', 'failed')),
    PRIMARY KEY (run_id, category, module, item_id)
);
SELECT kit.keep('consent.run_item', 'state');

CREATE FUNCTION consent.guard_run() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_TABLE_NAME = 'run' THEN
        IF TG_OP = 'UPDATE' AND (OLD.state <> 'running' OR NEW.id <> OLD.id
            OR NEW.day <> OLD.day) THEN
            RAISE EXCEPTION 'an ended run stays' USING ERRCODE = 'WC003';
        END IF;
    ELSIF TG_OP = 'INSERT' THEN
        IF NEW.outcome NOT IN ('pending', 'held') THEN
            RAISE EXCEPTION 'an item is not acted on yet' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.outcome <> 'pending' OR (NEW.run_id, NEW.category, NEW.module, NEW.item_id,
            NEW.subjects) IS DISTINCT FROM (OLD.run_id, OLD.category, OLD.module, OLD.item_id,
            OLD.subjects) THEN
        RAISE EXCEPTION 'an item is counted once' USING ERRCODE = 'WC003';
    END IF;
    -- CNS-061 and CNS-063, whoever writes.
    IF TG_TABLE_NAME = 'run_item' THEN
        IF NEW.outcome IN ('pending', 'done') THEN
            PERFORM pg_advisory_xact_lock_shared(7390, 0);
            IF NOT consent.rules_complete() THEN
                RAISE EXCEPTION 'retention is not configured' USING ERRCODE = 'WC003';
            END IF;
            IF TG_OP = 'INSERT' AND consent.covered(NEW.subjects, NEW.category) THEN
                RAISE EXCEPTION 'a hold covers the item' USING ERRCODE = 'WC003';
            END IF;
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON consent.run
    FOR EACH ROW EXECUTE FUNCTION consent.guard_run();
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON consent.run_item
    FOR EACH ROW EXECUTE FUNCTION consent.guard_run();

-- RUN: the caller holds the run until the lease ends. BUSY: another one does. DONE: today's run
-- has ended. FAILED: the configuration is incomplete; NEW_FAILED the first time today.
CREATE FUNCTION consent.open_run(p_id uuid, p_lease_ms bigint, OUT outcome text, OUT run_id text)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    old consent.run;
    until_at timestamptz := clock_timestamp() + p_lease_ms * interval '1 millisecond';
BEGIN
    PERFORM pg_advisory_xact_lock(7391, 0);
    SELECT * INTO old FROM consent.run AS r WHERE r.state = 'running' FOR UPDATE;
    IF old.id IS NOT NULL THEN
        run_id := old.id::text;
        IF old.lease_until > clock_timestamp() THEN
            outcome := 'BUSY';
        ELSE
            UPDATE consent.run AS r SET lease_until = until_at WHERE r.id = old.id;
            outcome := 'RUN';
        END IF;
        RETURN;
    END IF;
    SELECT * INTO old FROM consent.run AS r WHERE r.day = current_date
        ORDER BY r.started_at DESC LIMIT 1;
    IF NOT consent.rules_complete() THEN
        IF old.state = 'failed' THEN
            outcome := 'FAILED';
            run_id := old.id::text;
            RETURN;
        END IF;
        INSERT INTO consent.run (id, day, state, ended_at)
        VALUES (p_id, current_date, 'failed', clock_timestamp());
        outcome := 'NEW_FAILED';
    ELSIF old.id IS NOT NULL AND old.state <> 'failed' THEN
        outcome := 'DONE';
        run_id := old.id::text;
        RETURN;
    ELSE
        INSERT INTO consent.run (id, day, state, lease_until)
        VALUES (p_id, current_date, 'running', until_at);
        outcome := 'RUN';
    END IF;
    run_id := p_id::text;
END;
$$;

-- Records the items whose period has ended, counts those under a hold, and returns at most
-- p_limit items of this module and category that are still to be acted on, those of a stopped
-- run too. The caller asks again before each such claim, so a hold placed meanwhile stops them.
CREATE FUNCTION consent.claim(
    p_run uuid, p_category text, p_module text, p_items jsonb, p_lease_ms bigint, p_limit integer
) RETURNS SETOF text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    days integer;
BEGIN
    PERFORM pg_advisory_xact_lock_shared(7390, 0);
    UPDATE consent.run AS r
    SET lease_until = clock_timestamp() + p_lease_ms * interval '1 millisecond'
    WHERE r.id = p_run AND r.state = 'running';
    IF NOT FOUND OR NOT consent.rules_complete() THEN
        RETURN;
    END IF;
    SELECT r.period_days INTO days FROM consent.retention_rule AS r
    WHERE r.category = p_category;
    INSERT INTO consent.run_item (run_id, category, module, item_id, subjects, outcome)
    SELECT p_run, p_category, p_module, i.id, i.subjects,
        CASE WHEN consent.covered(i.subjects, p_category) THEN 'held' ELSE 'pending' END
    FROM (SELECT e ->> 'id' AS id,
            ARRAY(SELECT jsonb_array_elements_text(e -> 'subjects')) AS subjects,
            (e ->> 'startedAt')::timestamptz AS started_at
        FROM jsonb_array_elements(p_items) AS e) AS i
    -- The database, not the module that lists them, says when a period has ended.
    WHERE i.started_at <= clock_timestamp() - days * interval '1 day'
    ORDER BY i.id
    ON CONFLICT DO NOTHING;
    UPDATE consent.run_item AS i SET outcome = 'held' WHERE i.run_id = p_run
        AND i.category = p_category AND i.module = p_module AND i.outcome = 'pending'
        AND consent.covered(i.subjects, i.category);
    RETURN QUERY SELECT i.item_id FROM consent.run_item AS i WHERE i.run_id = p_run
        AND i.category = p_category AND i.module = p_module AND i.outcome = 'pending'
        ORDER BY i.item_id LIMIT p_limit;
END;
$$;

CREATE FUNCTION consent.close_run(p_run uuid, p_blocked boolean) RETURNS text
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    UPDATE consent.run AS r SET ended_at = clock_timestamp(), lease_until = NULL,
        state = CASE WHEN p_blocked OR NOT consent.rules_complete() THEN 'failed'
            WHEN EXISTS (SELECT FROM consent.run_item AS i WHERE i.run_id = p_run
                AND i.outcome IN ('pending', 'failed')) THEN 'finished_with_failures'
            ELSE 'finished' END
    WHERE r.id = p_run AND r.state = 'running'
    RETURNING r.state;
$$;

CREATE FUNCTION consent.run_json(r consent.run) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('id', r.id,
        'startedAt', consent.instant(r.started_at), 'endedAt', consent.instant(r.ended_at),
        'state', 'CONSENT_RUN_STATE_' || upper(r.state),
        'counts', (SELECT coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object(
                'category', c.category, 'module', c.module, 'found', c.found::text,
                'done', nullif(c.done, 0)::text, 'held', nullif(c.held, 0)::text,
                'failed', nullif(c.failed, 0)::text)) ORDER BY c.category, c.module), '[]')
            FROM (SELECT i.category, i.module, count(*) AS found,
                    count(*) FILTER (WHERE i.outcome = 'done') AS done,
                    count(*) FILTER (WHERE i.outcome = 'held') AS held,
                    count(*) FILTER (WHERE i.outcome = 'failed') AS failed
                FROM consent.run_item AS i WHERE i.run_id = r.id
                GROUP BY i.category, i.module) AS c)))::text;
$$;

GRANT EXECUTE ON FUNCTION consent.categories(), consent.hold_json(consent.hold),
    consent.covered(text[], text), consent.rules_complete(), consent.run_json(consent.run)
    TO consent_write, consent_read;
GRANT EXECUTE ON FUNCTION consent.open_run(uuid, bigint),
    consent.claim(uuid, text, text, jsonb, bigint, integer), consent.close_run(uuid, boolean)
    TO consent_write;
