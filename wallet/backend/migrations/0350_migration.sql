-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Schema and roles. Each table that follows is registered with kit.keep, which
-- gives the rights of the roles; rules that protect money are constraints here.

SELECT kit.add_module('migration');
SELECT kit.add_part('migration', '{migration}', '{}');

-- One effect for each key of a caller and an operation.
CREATE TABLE migration.request (
    caller    text  NOT NULL,
    operation text  NOT NULL,
    key       uuid  NOT NULL,
    content   bytea NOT NULL,
    answer    text,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('migration.request', 'history');

CREATE FUNCTION migration.take_key(
    p_caller text, p_operation text, p_key uuid, p_content bytea,
    OUT outcome text, OUT first_answer text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found migration.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7350, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM migration.request AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = p_content THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END $$;

CREATE FUNCTION migration.keep_answer(
    p_caller text, p_operation text, p_key uuid, p_content bytea, p_answer text
) RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO migration.request (caller, operation, key, content, answer)
    VALUES (p_caller, p_operation, p_key, p_content, p_answer);
$$;

REVOKE INSERT, UPDATE, DELETE ON migration.request FROM migration_write;
GRANT EXECUTE ON FUNCTION migration.take_key(text, text, uuid, bytea),
    migration.keep_answer(text, text, uuid, bytea, text) TO migration_write;

CREATE TABLE migration.run (
    id              uuid        PRIMARY KEY,
    use_kind        text        NOT NULL
        CHECK (use_kind IN ('first_start', 'link_customers', 'mode_change', 'leaving')),
    environment     text        NOT NULL CHECK (environment IN ('test', 'live_copy', 'live')),
    state           text        NOT NULL CHECK (state IN ('prepared', 'checked', 'trial',
        'approved', 'running', 'compared', 'accepted', 'finished', 'rolled_back', 'failed')),
    object_types    text[]      NOT NULL,
    segments        text[]      NOT NULL,
    regions         text[]      NOT NULL,
    updates         boolean     NOT NULL,
    prepared_by     text        NOT NULL,
    approved_by     text,
    accepted_by     text,
    trial_of        uuid        REFERENCES migration.run,
    approved_digest bytea,
    checkpoint      bigint      NOT NULL DEFAULT 0 CHECK (checkpoint >= 0),
    generation      integer     NOT NULL DEFAULT 0,
    paused          boolean     NOT NULL DEFAULT false,
    failure         integer,
    created_at      timestamptz NOT NULL DEFAULT transaction_timestamp(),
    ended_at        timestamptz,
    CHECK (approved_by IS NULL OR approved_by <> prepared_by),
    CHECK (accepted_by IS NULL OR (accepted_by <> prepared_by AND approved_by IS NOT NULL)),
    CHECK (state NOT IN ('approved', 'running', 'compared', 'accepted', 'finished', 'failed')
        OR (approved_by IS NOT NULL AND approved_digest IS NOT NULL)),
    CHECK (state NOT IN ('accepted', 'finished') OR accepted_by IS NOT NULL)
);
-- MIG-005: at most one run writes.
CREATE UNIQUE INDEX run_one_running ON migration.run ((true)) WHERE state = 'running';
CREATE INDEX run_ended ON migration.run (ended_at) WHERE ended_at IS NOT NULL;
SELECT kit.keep('migration.run', 'state');

-- The files of a run; only the reference to the sealed content and its hash.
CREATE TABLE migration.file (
    run_id      uuid        NOT NULL REFERENCES migration.run,
    object_type text        NOT NULL,
    version     integer     NOT NULL,
    reference   text        NOT NULL,
    sha256      bytea       NOT NULL,
    size        bigint      NOT NULL CHECK (size > 0),
    deleted_at  timestamptz,
    PRIMARY KEY (run_id, object_type)
);
SELECT kit.keep('migration.file', 'state');

-- What a trial has proven: these files passed in this environment.
CREATE TABLE migration.proof (
    digest      bytea NOT NULL,
    environment text  NOT NULL CHECK (environment IN ('test', 'live_copy')),
    run_id      uuid  NOT NULL REFERENCES migration.run,
    PRIMARY KEY (digest, environment, run_id)
);
SELECT kit.keep('migration.proof', 'history');

CREATE TABLE migration.figure (
    run_id uuid   NOT NULL REFERENCES migration.run,
    phase  text   NOT NULL CHECK (phase IN ('trial', 'real')),
    name   text   NOT NULL,
    value  bigint NOT NULL,
    PRIMARY KEY (run_id, phase, name)
);
SELECT kit.keep('migration.figure', 'state');

CREATE TABLE migration.explanation (
    run_id     uuid NOT NULL REFERENCES migration.run,
    difference text NOT NULL,
    cause      text NOT NULL,
    PRIMARY KEY (run_id, difference)
);
SELECT kit.keep('migration.explanation', 'history');

-- The files and template versions of a run as one hash (MIG-002).
CREATE FUNCTION migration.files_digest(p_run uuid) RETURNS bytea
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT sha256(convert_to(coalesce(string_agg(
        f.object_type || '|' || f.version || '|' || encode(f.sha256, 'hex'), ',' ORDER BY f.object_type),
        ''), 'UTF8'))
    FROM migration.file AS f WHERE f.run_id = p_run;
$$;

CREATE FUNCTION migration.proven(p_run uuid) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT count(DISTINCT p.environment) = 2 FROM migration.proof AS p
    WHERE p.digest = migration.files_digest(p_run);
$$;

-- Figures that differ between trial and real run and have no explanation (MIG-003).
CREATE FUNCTION migration.unexplained(p_run uuid) RETURNS bigint
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT count(*) FROM (
        SELECT coalesce(t.name, r.name) AS name
        FROM (SELECT * FROM migration.figure WHERE run_id = p_run AND phase = 'trial') AS t
        FULL JOIN (SELECT * FROM migration.figure WHERE run_id = p_run AND phase = 'real') AS r
            ON t.name = r.name
        WHERE coalesce(t.value, 0) <> coalesce(r.value, 0)) AS d
    WHERE NOT EXISTS (SELECT FROM migration.explanation AS e
        WHERE e.run_id = p_run AND e.difference = d.name);
$$;

CREATE FUNCTION migration.guard_run() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'prepared' OR NEW.approved_by IS NOT NULL THEN
            RAISE EXCEPTION 'a run begins prepared' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.use_kind, NEW.environment, NEW.updates, NEW.prepared_by, NEW.object_types)
        IS DISTINCT FROM
        (OLD.id, OLD.use_kind, OLD.environment, OLD.updates, OLD.prepared_by, OLD.object_types)
        OR (OLD.approved_by IS NOT NULL AND (NEW.approved_by, NEW.approved_digest)
            IS DISTINCT FROM (OLD.approved_by, OLD.approved_digest))
        OR OLD.state IN ('finished', 'rolled_back') AND NEW.state <> OLD.state
    THEN
        RAISE EXCEPTION 'what was decided on a run stays' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state THEN
        IF (OLD.state, NEW.state) NOT IN (('prepared', 'checked'), ('checked', 'prepared'),
            ('checked', 'trial'), ('trial', 'prepared'), ('trial', 'approved'),
            ('approved', 'running'), ('running', 'compared'), ('running', 'failed'),
            ('running', 'rolled_back'), ('compared', 'accepted'), ('compared', 'rolled_back'),
            ('accepted', 'finished'), ('failed', 'running'), ('failed', 'rolled_back'))
        THEN
            RAISE EXCEPTION 'no such transition of a run' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.environment = 'live' AND NEW.state IN ('trial', 'approved', 'running')
            AND NOT migration.proven(NEW.id) THEN
            RAISE EXCEPTION 'a live run needs both trials' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.state IN ('approved', 'running')
            AND NEW.approved_digest IS DISTINCT FROM migration.files_digest(NEW.id) THEN
            RAISE EXCEPTION 'the files are not the approved ones' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.state = 'accepted' AND migration.unexplained(NEW.id) > 0 THEN
            RAISE EXCEPTION 'a difference is not explained' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.state IN ('finished', 'rolled_back') THEN
            NEW.ended_at := transaction_timestamp();
        END IF;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_run BEFORE INSERT OR UPDATE ON migration.run
    FOR EACH ROW EXECUTE FUNCTION migration.guard_run();

-- A file changes only before approval; it is marked deleted only after the run ended.
CREATE FUNCTION migration.guard_file() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    now_state text;
BEGIN
    SELECT r.state INTO now_state FROM migration.run AS r WHERE r.id = NEW.run_id;
    IF TG_OP = 'UPDATE' AND (NEW.run_id, NEW.object_type, NEW.version, NEW.reference, NEW.sha256, NEW.size)
        IS NOT DISTINCT FROM (OLD.run_id, OLD.object_type, OLD.version, OLD.reference, OLD.sha256, OLD.size)
    THEN
        IF now_state NOT IN ('finished', 'rolled_back') THEN
            RAISE EXCEPTION 'the run has not ended' USING ERRCODE = 'WC003';
        END IF;
    ELSIF now_state NOT IN ('prepared', 'checked', 'trial') OR NEW.deleted_at IS NOT NULL THEN
        RAISE EXCEPTION 'the files of this run are fixed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_file BEFORE INSERT OR UPDATE ON migration.file
    FOR EACH ROW EXECUTE FUNCTION migration.guard_file();

CREATE FUNCTION migration.guard_proof() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM migration.run AS r WHERE r.id = NEW.run_id
        AND r.environment = NEW.environment AND r.state = 'checked')
        OR NEW.digest IS DISTINCT FROM migration.files_digest(NEW.run_id) THEN
        RAISE EXCEPTION 'a proof comes from a checked run of its files' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_proof BEFORE INSERT ON migration.proof
    FOR EACH ROW EXECUTE FUNCTION migration.guard_proof();
