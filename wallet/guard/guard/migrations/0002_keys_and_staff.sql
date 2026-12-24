-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The registers of the keys of persons and of the staff. What has ended never returns, and a
-- new key or a new right is never dated before the last decision.

ALTER TABLE guard.approval_key
    ADD COLUMN enrolment bytea CHECK (octet_length(enrolment) = 32),
    ADD COLUMN content   text,
    ADD COLUMN shown     text,
    ADD COLUMN pin_proof text;
CREATE INDEX approval_key_added ON guard.approval_key (added_at) WHERE kind = 'phone';

-- An end is kept also for a key that has not arrived yet.
CREATE TABLE guard.ended_key (
    thumbprint text PRIMARY KEY,
    at         bigint NOT NULL
);

-- What starts a quiet period beside a new key.
CREATE TABLE guard.quiet (
    party_id text NOT NULL,
    cause    text NOT NULL CHECK (cause IN ('pin', 'phone')),
    event    bigint NOT NULL,
    since    bigint NOT NULL,
    PRIMARY KEY (party_id, cause, event)
);

CREATE TABLE guard.staff_ceremony (
    n       bigint PRIMARY KEY CHECK (n > 0),
    payload bytea NOT NULL CHECK (octet_length(payload) = 32)
);

CREATE TABLE guard.staff_credential (
    n           bigint GENERATED ALWAYS AS IDENTITY UNIQUE,
    credential  bytea PRIMARY KEY,
    staff       text NOT NULL,
    public_key  bytea NOT NULL UNIQUE CHECK (octet_length(public_key) = 65),
    first_day   text NOT NULL,
    last_day    text NOT NULL,
    acts_from   bigint NOT NULL,
    by_ceremony boolean NOT NULL,
    ended       boolean NOT NULL DEFAULT false
);
CREATE INDEX staff_credential_staff ON guard.staff_credential (staff);

CREATE TABLE guard.staff_assigned (
    n         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    staff     text NOT NULL,
    kind      text NOT NULL CHECK (kind IN ('permission', 'group')),
    name      text NOT NULL,
    first_day text NOT NULL,
    last_day  text NOT NULL,
    acts_from bigint NOT NULL,
    ended     boolean NOT NULL DEFAULT false
);
CREATE INDEX staff_assigned_staff ON guard.staff_assigned (staff, kind, name);

-- Persons who have ended for good.
CREATE TABLE guard.staff_gone (staff text PRIMARY KEY);

-- When an assignment was last taken away: nothing signed before acts afterwards.
CREATE TABLE guard.staff_withdrawn (
    staff text NOT NULL,
    kind  text NOT NULL,
    name  text NOT NULL,
    at    bigint NOT NULL,
    PRIMARY KEY (staff, kind, name, at)
);

-- Each signed content of an entry enters once.
CREATE TABLE guard.staff_content (hash bytea PRIMARY KEY);

CREATE FUNCTION guard.enter_key() RETURNS trigger
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    IF EXISTS (SELECT FROM guard.ended_key WHERE thumbprint = NEW.thumbprint) THEN
        RAISE EXCEPTION 'guard: what has ended stays ended';
    END IF;
    IF NEW.added_at < (SELECT last_at FROM guard.head) THEN
        RAISE EXCEPTION 'guard: a key is not dated back';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER enter BEFORE INSERT ON guard.approval_key
    FOR EACH ROW EXECUTE FUNCTION guard.enter_key();

CREATE FUNCTION guard.end_key() RETURNS trigger
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    UPDATE guard.approval_key SET ended = true WHERE thumbprint = NEW.thumbprint AND NOT ended;
    RETURN NULL;
END
$$;
CREATE TRIGGER ends AFTER INSERT ON guard.ended_key
    FOR EACH ROW EXECUTE FUNCTION guard.end_key();

CREATE FUNCTION guard.stays_waiting() RETURNS trigger
    LANGUAGE plpgsql SET search_path = pg_catalog
AS $$
BEGIN
    IF OLD.waiting AND NOT NEW.waiting THEN
        RAISE EXCEPTION 'guard: a waiting key is not released here';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER waits BEFORE UPDATE ON guard.approval_key
    FOR EACH ROW EXECUTE FUNCTION guard.stays_waiting();

-- What concerns the administrators of the guard waits at least a day.
CREATE FUNCTION guard.guard_waits() RETURNS trigger
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
DECLARE guards boolean;
BEGIN
    IF TG_TABLE_NAME = 'staff_assigned' THEN
        guards := (NEW.kind = 'group' AND NEW.name = 'guard')
            OR (NEW.kind = 'permission' AND NEW.name LIKE 'wallet.guard.%');
    ELSE
        guards := EXISTS (SELECT FROM guard.staff_assigned a WHERE a.staff = NEW.staff
            AND a.kind = 'group' AND a.name = 'guard' AND NOT a.ended);
    END IF;
    IF guards AND NEW.acts_from < (SELECT last_at FROM guard.head) + 86400000 THEN
        RAISE EXCEPTION 'guard: an administrator of the guard waits';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER waits BEFORE INSERT ON guard.staff_assigned
    FOR EACH ROW EXECUTE FUNCTION guard.guard_waits();
CREATE TRIGGER waits BEFORE INSERT ON guard.staff_credential
    FOR EACH ROW EXECUTE FUNCTION guard.guard_waits();

CREATE TRIGGER forward BEFORE UPDATE ON guard.staff_credential
    FOR EACH ROW EXECUTE FUNCTION guard.only_forward();
CREATE TRIGGER forward BEFORE UPDATE ON guard.staff_assigned
    FOR EACH ROW EXECUTE FUNCTION guard.only_forward();

DO $$
DECLARE name text;
BEGIN
    FOREACH name IN ARRAY ARRAY['ended_key', 'quiet', 'staff_ceremony', 'staff_credential',
        'staff_assigned', 'staff_gone', 'staff_withdrawn', 'staff_content'] LOOP
        EXECUTE format('CREATE TRIGGER kept BEFORE DELETE OR TRUNCATE ON guard.%I
            FOR EACH STATEMENT EXECUTE FUNCTION guard.refuse()', name);
        EXECUTE format('CREATE TRIGGER changed AFTER INSERT OR UPDATE ON guard.%I
            FOR EACH STATEMENT EXECUTE FUNCTION guard.registers_changed()', name);
        EXECUTE format('GRANT SELECT, INSERT ON guard.%I TO wallet_guard', name);
    END LOOP;
END
$$;

REVOKE ALL ON FUNCTION guard.enter_key(), guard.end_key(), guard.stays_waiting(),
    guard.guard_waits() FROM PUBLIC;
GRANT UPDATE (waiting) ON guard.approval_key TO wallet_guard;
GRANT UPDATE (ended) ON guard.staff_credential, guard.staff_assigned TO wallet_guard;
