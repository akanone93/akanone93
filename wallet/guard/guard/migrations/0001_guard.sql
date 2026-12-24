-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Schema `guard`. The owner of the database runs it; the program signs in as `wallet_guard`,
-- which owns nothing. The single use of a consent, the caps, the cover, the order of the permits
-- and the fact that nothing of them is changed or deleted are kept here as well as in the
-- program. Times are milliseconds since 1970 in UTC.

DO $$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'wallet_guard') THEN
        CREATE ROLE wallet_guard LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
    END IF;
END
$$;

CREATE SCHEMA guard;
REVOKE ALL ON SCHEMA guard FROM PUBLIC;
GRANT USAGE ON SCHEMA guard TO wallet_guard;

-- Registers. Every change raises the one number of `registers`.

CREATE TABLE guard.registers (
    one     boolean PRIMARY KEY DEFAULT true CHECK (one),
    version bigint NOT NULL
);
INSERT INTO guard.registers (version) VALUES (1);

CREATE TABLE guard.approval_key (
    thumbprint text PRIMARY KEY,
    party_id   text NOT NULL,
    kind       text NOT NULL CHECK (kind IN ('approval', 'phone')),
    public_key bytea NOT NULL CHECK (octet_length(public_key) = 65),
    added_at   bigint NOT NULL,
    ended      boolean NOT NULL DEFAULT false,
    waiting    boolean NOT NULL DEFAULT false
);
CREATE INDEX approval_key_party ON guard.approval_key (party_id);

CREATE TABLE guard.release (
    digest    text PRIMARY KEY,
    languages text[] NOT NULL,
    ended     boolean NOT NULL DEFAULT false
);
CREATE INDEX release_acting ON guard.release (digest) WHERE NOT ended;

CREATE TABLE guard.policy (
    version      integer PRIMARY KEY CHECK (version > 0),
    content      text NOT NULL,
    digest       bytea NOT NULL CHECK (octet_length(digest) = 32),
    effective_at bigint NOT NULL
);

CREATE TABLE guard.stop (
    n           bigint PRIMARY KEY CHECK (n > 0),
    statement   text NOT NULL,
    scope       text NOT NULL,
    restriction text NOT NULL,
    level       text,
    until       bigint
);
CREATE INDEX stop_until ON guard.stop (until);
CREATE INDEX stop_level ON guard.stop (n) WHERE level IS NOT NULL;

-- What is counted.

CREATE TABLE guard.head (
    one     boolean PRIMARY KEY DEFAULT true CHECK (one),
    n       bigint NOT NULL,
    hash    bytea NOT NULL,
    last_at bigint NOT NULL
);
INSERT INTO guard.head (n, hash, last_at) VALUES (0, decode(repeat('00', 32), 'hex'), 0);

-- The last statement of the watch.
CREATE TABLE guard.watch (
    one      boolean PRIMARY KEY DEFAULT true CHECK (one),
    at       bigint NOT NULL,
    received bigint NOT NULL
);

CREATE TABLE guard.cover (
    account           text PRIMARY KEY,
    owner             text NOT NULL,
    currency          text NOT NULL,
    available         bigint NOT NULL CHECK (available >= 0),
    batch             bigint NOT NULL,
    permits_contained bigint NOT NULL CHECK (permits_contained >= 0)
);

-- One row for each answer, granted or refused.
CREATE TABLE guard.permit (
    n                bigint PRIMARY KEY,
    id               text UNIQUE,
    instruction_hash bytea NOT NULL UNIQUE CHECK (octet_length(instruction_hash) = 32),
    instruction_id   text NOT NULL UNIQUE,
    request_key      text NOT NULL UNIQUE,
    part             text NOT NULL,
    movement         text NOT NULL,
    relied           text[] NOT NULL DEFAULT '{}',
    relied_keys      text[] NOT NULL DEFAULT '{}',
    posting          boolean NOT NULL,
    party            text,
    owner            text NOT NULL,
    from_account     text NOT NULL,
    to_hash          bytea NOT NULL,
    connector        text,
    op               text,
    amount           bigint NOT NULL CHECK (amount > 0),
    charges          bigint NOT NULL CHECK (charges >= 0),
    allowance        bigint NOT NULL CHECK (allowance >= 0),
    held             bigint,
    currency         text NOT NULL,
    result           text NOT NULL,
    again            bigint,
    cover_batch      bigint,
    policy_version   integer,
    at               bigint NOT NULL,
    expires          bigint NOT NULL,
    day              bigint NOT NULL,
    evidence         bytea,
    replaces         bigint UNIQUE REFERENCES guard.permit (n),
    statement        text,
    permit_hash      bytea,
    prev             bytea NOT NULL,
    hash             bytea NOT NULL,
    CHECK ((result = 'granted') = (id IS NOT NULL)),
    CHECK ((statement IS NULL) = (permit_hash IS NULL)),
    CHECK (result = 'granted' OR statement IS NULL)
);
-- A movement leaves once; another permit only in the place of one that is proven dead.
CREATE UNIQUE INDEX permit_first ON guard.permit (part, posting)
    WHERE result = 'granted' AND replaces IS NULL;
CREATE INDEX permit_movement ON guard.permit (from_account, movement) WHERE result = 'granted';
CREATE INDEX permit_part ON guard.permit (part) WHERE result = 'granted';
CREATE INDEX permit_account ON guard.permit (from_account, n) WHERE result = 'granted';
CREATE INDEX permit_paid ON guard.permit (party, to_hash) WHERE result = 'granted';

-- The allowance beyond the cover: once for each owner and day.
CREATE TABLE guard.allowance (
    owner text NOT NULL,
    day   bigint NOT NULL,
    n     bigint NOT NULL REFERENCES guard.permit (n) DEFERRABLE INITIALLY DEFERRED,
    PRIMARY KEY (owner, day)
);

CREATE TABLE guard.consent (
    reference   text PRIMARY KEY,
    hash        bytea NOT NULL,
    most_amount bigint,
    most_count  bigint,
    used_amount bigint NOT NULL CHECK (used_amount >= 0),
    used_count  bigint NOT NULL CHECK (used_count > 0),
    CHECK (most_amount IS NULL OR used_amount <= most_amount),
    CHECK (most_count IS NULL OR used_count <= most_count)
);

CREATE TABLE guard.consent_item (
    reference text NOT NULL REFERENCES guard.consent (reference),
    item      text NOT NULL,
    part      text NOT NULL,
    n         bigint NOT NULL REFERENCES guard.permit (n),
    PRIMARY KEY (reference, item)
);

CREATE TABLE guard.statement_used (
    issuer text NOT NULL,
    id     text NOT NULL,
    hash   bytea NOT NULL,
    part   text NOT NULL,
    PRIMARY KEY (issuer, id)
);

CREATE TABLE guard.counter (
    scope       text NOT NULL,
    window_kind text NOT NULL CHECK (window_kind IN ('minute', 'hour', 'day')),
    currency    text NOT NULL,
    start       bigint NOT NULL,
    amount      bigint NOT NULL CHECK (amount >= 0),
    count       bigint NOT NULL CHECK (count > 0),
    most_amount bigint,
    most_count  bigint,
    span        bigint NOT NULL CHECK (span >= 0),
    PRIMARY KEY (scope, window_kind, start, currency)
);

-- Rules.

CREATE FUNCTION guard.registers_changed() RETURNS trigger
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$ BEGIN UPDATE guard.registers SET version = version + 1; RETURN NULL; END $$;

DO $$
DECLARE name text;
BEGIN
    FOREACH name IN ARRAY ARRAY['approval_key', 'release', 'policy', 'stop'] LOOP
        EXECUTE format('CREATE TRIGGER changed AFTER INSERT OR UPDATE OR DELETE ON guard.%I
            FOR EACH STATEMENT EXECUTE FUNCTION guard.registers_changed()', name);
    END LOOP;
END
$$;

-- One decision at a time is stored, and no register changes while it is. Lock order: head, then
-- registers.
CREATE FUNCTION guard.lock_head(OUT last_at bigint, OUT version bigint)
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    SELECT h.last_at INTO last_at FROM guard.head h FOR UPDATE;
    SELECT r.version INTO version FROM guard.registers r FOR SHARE;
END
$$;

CREATE FUNCTION guard.refuse() RETURNS trigger
    LANGUAGE plpgsql SET search_path = pg_catalog
AS $$ BEGIN RAISE EXCEPTION 'guard: % of % is refused', TG_OP, TG_TABLE_NAME; END $$;

-- Numbers without gaps, the chain, time that never goes back, and the cover.
CREATE FUNCTION guard.enter_permit() RETURNS trigger
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
DECLARE
    head guard.head;
    seen guard.cover;
    before guard.permit;
    outstanding numeric;
BEGIN
    SELECT * INTO head FROM guard.head FOR UPDATE;
    IF NEW.at < head.last_at THEN
        RAISE EXCEPTION 'guard: time went back';
    END IF;
    IF NEW.statement IS NOT NULL THEN
        RAISE EXCEPTION 'guard: signed before it is stored';
    END IF;
    IF NEW.result = 'granted' THEN
        IF NEW.replaces IS NOT NULL THEN
            SELECT * INTO before FROM guard.permit WHERE n = NEW.replaces;
            IF before.result <> 'granted' OR before.part <> NEW.part OR before.posting <> NEW.posting
                OR before.amount <> NEW.amount OR before.currency <> NEW.currency
                OR before.permit_hash IS NULL OR before.expires > NEW.at THEN
                RAISE EXCEPTION 'guard: the attempt before is not over';
            END IF;
        END IF;
        SELECT * INTO seen FROM guard.cover WHERE account = NEW.from_account;
        IF NOT FOUND OR seen.owner <> NEW.owner OR seen.currency <> NEW.currency THEN
            RAISE EXCEPTION 'guard: no cover';
        END IF;
        IF NEW.held IS NOT NULL THEN
            -- One hold covers all parts of its movement together.
            SELECT coalesce(sum(taken), 0) INTO outstanding FROM (
                SELECT max(p.amount + p.charges) AS taken FROM guard.permit p
                WHERE p.from_account = NEW.from_account AND p.movement = NEW.movement
                    AND p.currency = NEW.currency AND p.result = 'granted' AND p.held IS NOT NULL
                    AND p.part <> NEW.part
                    AND NOT EXISTS (SELECT FROM guard.permit r WHERE r.replaces = p.n)
                GROUP BY p.part) parts;
            IF outstanding + NEW.amount + NEW.charges > NEW.held OR NEW.allowance <> 0 THEN
                RAISE EXCEPTION 'guard: not covered by the hold';
            END IF;
        ELSE
            SELECT coalesce(sum(p.amount + p.charges), 0) INTO outstanding FROM guard.permit p
                WHERE p.from_account = NEW.from_account AND p.result = 'granted'
                    AND p.n > seen.permits_contained AND p.n IS DISTINCT FROM NEW.replaces
                    AND NOT EXISTS (SELECT FROM guard.permit r WHERE r.replaces = p.n);
            IF outstanding + NEW.amount + NEW.charges > seen.available::numeric + NEW.allowance THEN
                RAISE EXCEPTION 'guard: not covered';
            END IF;
        END IF;
    END IF;
    NEW.n := head.n + 1;
    NEW.prev := head.hash;
    -- Every column is covered but the signed statement, which is added later.
    NEW.hash := sha256(head.hash || convert_to(
        (to_jsonb(NEW) - 'hash' - 'statement' - 'permit_hash')::text, 'UTF8'));
    IF NEW.allowance > 0 THEN
        INSERT INTO guard.allowance (owner, day, n) VALUES (NEW.owner, NEW.day, NEW.n);
    END IF;
    UPDATE guard.head SET n = NEW.n, hash = NEW.hash, last_at = NEW.at;
    RETURN NEW;
END
$$;
CREATE TRIGGER enter BEFORE INSERT ON guard.permit
    FOR EACH ROW EXECUTE FUNCTION guard.enter_permit();

-- The signed statement is added once; nothing else of a permit ever changes.
CREATE FUNCTION guard.sign_once() RETURNS trigger
    LANGUAGE plpgsql SET search_path = pg_catalog
AS $$
BEGIN
    IF OLD.statement IS NOT NULL OR NEW.statement IS NULL
        OR to_jsonb(NEW) - 'statement' - 'permit_hash'
            <> to_jsonb(OLD) - 'statement' - 'permit_hash' THEN
        RAISE EXCEPTION 'guard: a permit does not change';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER sign_once BEFORE UPDATE ON guard.permit
    FOR EACH ROW EXECUTE FUNCTION guard.sign_once();

-- What is used and counted only grows.
CREATE FUNCTION guard.consent_grows() RETURNS trigger
    LANGUAGE plpgsql SET search_path = pg_catalog
AS $$
BEGIN
    IF NEW.reference <> OLD.reference OR NEW.hash <> OLD.hash
        OR NEW.most_amount IS DISTINCT FROM OLD.most_amount
        OR NEW.most_count IS DISTINCT FROM OLD.most_count
        OR NEW.used_amount < OLD.used_amount OR NEW.used_count <= OLD.used_count THEN
        RAISE EXCEPTION 'guard: a use is not taken back';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER grows BEFORE UPDATE ON guard.consent
    FOR EACH ROW EXECUTE FUNCTION guard.consent_grows();

CREATE FUNCTION guard.counter_within() RETURNS trigger
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND (NEW.amount < OLD.amount OR NEW.count <= OLD.count) THEN
        RAISE EXCEPTION 'guard: a counter does not fall';
    END IF;
    IF NEW.most_amount IS NOT NULL AND NEW.most_amount < (
        SELECT sum(amount) FROM guard.counter
        WHERE scope = NEW.scope AND window_kind = NEW.window_kind AND currency = NEW.currency
            AND start BETWEEN NEW.start - NEW.span AND NEW.start) THEN
        RAISE EXCEPTION 'guard: the counter is above its cap';
    END IF;
    IF NEW.most_count IS NOT NULL AND NEW.most_count < (
        SELECT sum(count) FROM guard.counter
        WHERE scope = NEW.scope AND window_kind = NEW.window_kind
            AND start BETWEEN NEW.start - NEW.span AND NEW.start) THEN
        RAISE EXCEPTION 'guard: the number is above its cap';
    END IF;
    RETURN NULL;
END
$$;
CREATE TRIGGER within AFTER INSERT OR UPDATE ON guard.counter
    FOR EACH ROW EXECUTE FUNCTION guard.counter_within();

-- Orders are never taken back here, a key or release that has ended stays ended, and a cover
-- only becomes newer.
CREATE FUNCTION guard.only_forward() RETURNS trigger
    LANGUAGE plpgsql SET search_path = pg_catalog
AS $$
BEGIN
    IF TG_TABLE_NAME = 'cover' THEN
        IF NEW.batch <= OLD.batch OR NEW.permits_contained < OLD.permits_contained THEN
            RAISE EXCEPTION 'guard: an older cover';
        END IF;
    ELSIF OLD.ended AND NOT NEW.ended THEN
        RAISE EXCEPTION 'guard: what has ended stays ended';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER forward BEFORE UPDATE ON guard.cover
    FOR EACH ROW EXECUTE FUNCTION guard.only_forward();
CREATE TRIGGER forward BEFORE UPDATE ON guard.approval_key
    FOR EACH ROW EXECUTE FUNCTION guard.only_forward();
CREATE TRIGGER forward BEFORE UPDATE ON guard.release
    FOR EACH ROW EXECUTE FUNCTION guard.only_forward();

DO $$
DECLARE name text;
BEGIN
    FOREACH name IN ARRAY ARRAY['permit', 'allowance', 'consent', 'consent_item',
        'statement_used', 'counter', 'stop', 'policy', 'approval_key', 'release'] LOOP
        EXECUTE format('CREATE TRIGGER kept BEFORE DELETE OR TRUNCATE ON guard.%I
            FOR EACH STATEMENT EXECUTE FUNCTION guard.refuse()', name);
    END LOOP;
END
$$;

REVOKE ALL ON ALL FUNCTIONS IN SCHEMA guard FROM PUBLIC;
GRANT EXECUTE ON FUNCTION guard.lock_head() TO wallet_guard;

GRANT SELECT ON ALL TABLES IN SCHEMA guard TO wallet_guard;
REVOKE SELECT ON guard.head FROM wallet_guard;
GRANT INSERT ON guard.permit, guard.consent, guard.consent_item, guard.statement_used,
    guard.counter, guard.cover, guard.watch, guard.stop, guard.approval_key TO wallet_guard;
GRANT UPDATE (statement, permit_hash) ON guard.permit TO wallet_guard;
GRANT UPDATE (used_amount, used_count) ON guard.consent TO wallet_guard;
GRANT UPDATE (amount, count, most_amount, most_count, span) ON guard.counter TO wallet_guard;
GRANT UPDATE (owner, currency, available, batch, permits_contained) ON guard.cover TO wallet_guard;
GRANT UPDATE (at, received) ON guard.watch TO wallet_guard;
GRANT UPDATE (ended) ON guard.approval_key TO wallet_guard;
