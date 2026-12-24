-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Schema and roles. Each table that follows is registered with kit.keep, which
-- gives the rights of the roles; rules that protect money are constraints here.

SELECT kit.add_module('migration');
SELECT kit.add_part('migration', '{migration}', '{}');

-- One effect for each key of a caller and an operation.
CREATE TABLE migration.request (
    cause_id uuid NOT NULL,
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
    cause_id uuid NOT NULL,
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
    failure         text,
    attempts        integer     NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    report_hash     text,
    quality         text,
    created_at      timestamptz NOT NULL DEFAULT transaction_timestamp(),
    ended_at        timestamptz,
    CHECK (approved_by IS NULL OR approved_by <> prepared_by),
    CHECK (accepted_by IS NULL OR (accepted_by <> prepared_by AND approved_by IS NOT NULL)),
    CHECK (state NOT IN ('approved', 'running', 'compared', 'accepted', 'finished', 'failed')
        OR (approved_by IS NOT NULL AND approved_digest IS NOT NULL)),
    CHECK (state NOT IN ('accepted', 'finished') OR accepted_by IS NOT NULL),
    CHECK (state <> 'failed' OR failure IS NOT NULL)
);
-- MIG-005: at most one run writes.
CREATE UNIQUE INDEX run_one_running ON migration.run ((true)) WHERE state = 'running';
CREATE INDEX run_ended ON migration.run (ended_at) WHERE ended_at IS NOT NULL;
CREATE INDEX run_state ON migration.run (state);
SELECT kit.keep('migration.run', 'state');

-- The files of a run; only the reference to the sealed content and its hash.
CREATE TABLE migration.file (
    cause_id uuid NOT NULL,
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
    cause_id uuid NOT NULL,
    digest      bytea NOT NULL,
    environment text  NOT NULL CHECK (environment IN ('test', 'live_copy')),
    run_id      uuid  NOT NULL REFERENCES migration.run,
    PRIMARY KEY (digest, environment, run_id)
);
SELECT kit.keep('migration.proof', 'history');

CREATE TABLE migration.figure (
    cause_id uuid NOT NULL,
    run_id uuid   NOT NULL REFERENCES migration.run,
    phase  text   NOT NULL CHECK (phase IN ('trial', 'real')),
    name   text   NOT NULL,
    value  bigint NOT NULL,
    PRIMARY KEY (run_id, phase, name)
);
SELECT kit.keep('migration.figure', 'state');

CREATE TABLE migration.explanation (
    cause_id uuid NOT NULL,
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

-- One upload of a file, sent in parts; a later upload of the same kind replaces it.
CREATE TABLE migration.upload (
    cause_id uuid NOT NULL,
    run_id      uuid    NOT NULL REFERENCES migration.run,
    object_type text    NOT NULL,
    upload      integer NOT NULL,
    version     integer NOT NULL,
    size        bigint  NOT NULL CHECK (size > 0),
    sha256      text    NOT NULL,
    received    bigint  NOT NULL CHECK (received >= 0 AND received <= size),
    parts       integer NOT NULL CHECK (parts > 0),
    done        boolean NOT NULL DEFAULT false,
    CHECK (NOT done OR received = size),
    PRIMARY KEY (run_id, object_type, upload)
);
SELECT kit.keep('migration.upload', 'state');

CREATE TABLE migration.part (
    cause_id uuid NOT NULL,
    run_id      uuid    NOT NULL REFERENCES migration.run,
    object_type text    NOT NULL,
    upload      integer NOT NULL,
    position    integer NOT NULL CHECK (position >= 0),
    bytes       bigint  NOT NULL CHECK (bytes > 0),
    sealed      bytea,
    PRIMARY KEY (run_id, object_type, upload, position)
);
SELECT kit.keep('migration.part', 'state');

-- The lines of the files as they were checked. A repeated check is a new generation.
CREATE TABLE migration.line (
    cause_id uuid NOT NULL,
    run_id       uuid     NOT NULL REFERENCES migration.run,
    generation   integer  NOT NULL,
    step         smallint NOT NULL,
    object_type  text     NOT NULL,
    line         integer  NOT NULL CHECK (line > 0),
    key_hash     bytea    NOT NULL,
    content_hash bytea    NOT NULL,
    sealed       bytea,
    result       text     CHECK (result IN ('created', 'matched', 'skipped', 'rejected')),
    error_code   text,
    target       text,
    PRIMARY KEY (run_id, generation, step, line),
    CHECK ((result = 'rejected') = (error_code IS NOT NULL))
);
CREATE INDEX line_pending ON migration.line (run_id, generation, step, line) WHERE result IS NULL;
SELECT kit.keep('migration.line', 'state');

-- The error file (MIG-011): where and why, never a value.
CREATE TABLE migration.rejection (
    cause_id uuid NOT NULL,
    run_id      uuid     NOT NULL REFERENCES migration.run,
    generation  integer  NOT NULL,
    step        smallint NOT NULL,
    object_type text     NOT NULL,
    line        integer  NOT NULL,
    field       text     NOT NULL CHECK (field ~ '^[a-z0-9_]{1,40}$'),
    reason      text     NOT NULL CHECK (reason ~ '^[a-z0-9_]{1,40}$'),
    PRIMARY KEY (run_id, generation, step, line, field, reason)
);
SELECT kit.keep('migration.rejection', 'history');

CREATE TABLE migration.match (
    cause_id uuid NOT NULL,
    id          uuid     PRIMARY KEY,
    run_id      uuid     NOT NULL REFERENCES migration.run,
    generation  integer  NOT NULL,
    step        smallint NOT NULL,
    line        integer  NOT NULL,
    candidates  text     NOT NULL,
    attributes  text     NOT NULL,
    state       text     NOT NULL CHECK (state IN ('open', 'linked', 'create', 'rejected')),
    party_id    text,
    decided_by  text,
    CHECK ((state = 'linked') = (party_id IS NOT NULL)),
    CHECK (state = 'open' OR decided_by IS NOT NULL)
);
-- MIG-022: one party has one row of a run; one row has one party.
CREATE UNIQUE INDEX match_one_party ON migration.match (run_id, generation, party_id)
    WHERE state = 'linked';
CREATE UNIQUE INDEX match_one_line ON migration.match (run_id, generation, step, line);
SELECT kit.keep('migration.match', 'state');

-- What was taken over once, for each environment apart (MIG-013).
CREATE TABLE migration.imported (
    cause_id uuid NOT NULL,
    environment  text     NOT NULL,
    object_type  text     NOT NULL,
    key_hash     bytea    NOT NULL,
    target       text     NOT NULL,
    run_id       uuid     NOT NULL REFERENCES migration.run,
    line         integer  NOT NULL,
    content_hash bytea    NOT NULL,
    PRIMARY KEY (environment, object_type, key_hash)
);
SELECT kit.keep('migration.imported', 'state');

-- MIG-041: one opening balance for a wallet, whatever its source key says.
CREATE TABLE migration.opening (
    cause_id uuid NOT NULL,
    environment text    NOT NULL,
    wallet_id   text    NOT NULL,
    run_id      uuid    NOT NULL REFERENCES migration.run,
    currency    text    NOT NULL,
    amount      bigint  NOT NULL CHECK (amount >= 0),
    held        bigint  NOT NULL CHECK (held >= 0 AND held <= amount),
    posted      boolean NOT NULL,
    PRIMARY KEY (environment, wallet_id)
);
SELECT kit.keep('migration.opening', 'state');

-- The control totals of the old system and the confirmed safeguarded money (MIG-042).
CREATE TABLE migration.total (
    cause_id uuid NOT NULL,
    run_id      uuid   NOT NULL REFERENCES migration.run,
    currency    text   NOT NULL,
    old_total   bigint NOT NULL CHECK (old_total >= 0),
    safeguarded bigint,
    PRIMARY KEY (run_id, currency)
);
SELECT kit.keep('migration.total', 'state');

CREATE TABLE migration.signature (
    cause_id uuid NOT NULL,
    run_id uuid NOT NULL REFERENCES migration.run,
    signer text NOT NULL,
    totals text NOT NULL,
    PRIMARY KEY (run_id, totals, signer)
);
SELECT kit.keep('migration.signature', 'history');

CREATE TABLE migration.old_code (
    cause_id uuid NOT NULL,
    environment text        NOT NULL,
    value_hash  bytea       NOT NULL,
    till        text        NOT NULL,
    merchant_id text        NOT NULL,
    valid_until timestamptz NOT NULL,
    run_id      uuid        NOT NULL REFERENCES migration.run,
    PRIMARY KEY (environment, value_hash)
);
SELECT kit.keep('migration.old_code', 'history');

-- MIG-037: history taken over is read only; it is never a journal.
CREATE TABLE migration.history (
    cause_id uuid NOT NULL,
    environment text  NOT NULL,
    key_hash    bytea NOT NULL,
    wallet_id   text  NOT NULL,
    sealed      bytea NOT NULL,
    run_id      uuid  NOT NULL REFERENCES migration.run,
    PRIMARY KEY (environment, key_hash)
);
CREATE INDEX history_wallet ON migration.history (environment, wallet_id);
SELECT kit.keep('migration.history', 'history');

-- What was posted for the wallets of a run, by this run or an identical earlier one.
CREATE FUNCTION migration.posted(p_run uuid, p_currency text) RETURNS bigint
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(sum(o.amount), 0)::bigint
    FROM migration.run AS u
    JOIN migration.line AS l ON l.run_id = u.id AND l.generation = u.generation
        AND l.object_type = 'opening_balance' AND l.result IN ('created', 'skipped')
    JOIN migration.opening AS o ON o.environment = u.environment AND o.wallet_id = l.target
    WHERE u.id = p_run AND o.posted AND o.currency = p_currency;
$$;

-- Old, posted and safeguarded are one figure in every currency.
CREATE FUNCTION migration.balanced(p_run uuid) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT NOT EXISTS (SELECT FROM migration.total AS t WHERE t.run_id = p_run
            AND (t.safeguarded IS DISTINCT FROM t.old_total
                OR migration.posted(p_run, t.currency) <> t.old_total))
        AND NOT EXISTS (SELECT FROM migration.run AS u
            JOIN migration.line AS l ON l.run_id = u.id AND l.generation = u.generation
                AND l.object_type = 'opening_balance' AND l.result IN ('created', 'skipped')
            JOIN migration.opening AS o ON o.environment = u.environment AND o.wallet_id = l.target
            WHERE u.id = p_run AND NOT EXISTS (SELECT FROM migration.total AS t
                WHERE t.run_id = p_run AND t.currency = o.currency));
$$;

-- What the two finance persons sign (MIG-043).
CREATE FUNCTION migration.totals_hash(p_run uuid) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT encode(sha256(convert_to(p_run::text || ':' || coalesce(string_agg(
        t.currency || '|' || t.old_total || '|' || migration.posted(p_run, t.currency) || '|'
        || coalesce(t.safeguarded::text, '?'), ',' ORDER BY t.currency), ''), 'UTF8')), 'hex')
    FROM migration.total AS t WHERE t.run_id = p_run;
$$;

CREATE FUNCTION migration.signatures(p_run uuid) RETURNS bigint
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT count(*) FROM migration.signature AS s
    WHERE s.run_id = p_run AND s.totals = migration.totals_hash(p_run);
$$;
