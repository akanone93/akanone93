-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Schema `pin` of the PIN service. The owner of the database runs it; the program itself signs
-- in as `wallet_pin`, which owns nothing. The counting of wrong PINs, the single use of a
-- one-time number and the final answer of a call are kept here as well as in the program.

DO $$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'wallet_pin') THEN
        CREATE ROLE wallet_pin LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
    END IF;
END
$$;

CREATE SCHEMA pin;
REVOKE ALL ON SCHEMA pin FROM PUBLIC;
GRANT USAGE ON SCHEMA pin TO wallet_pin;

-- One transaction at a time for one person, over all instances.
CREATE FUNCTION pin.lock_person(person text) RETURNS void
    LANGUAGE sql VOLATILE STRICT
    SET search_path = pg_catalog
AS $$ SELECT pg_advisory_xact_lock(hashtextextended(person, 0)) $$;

-- The present PIN of a person. `waiting` is the state `active` with a `wait_until` that has not
-- passed. `round` rises when the counter begins again.
CREATE TABLE pin.verifier (
    party_id    text CHECK (party_id ~ '^pty_[0-7][0-9a-hjkmnp-tv-z]{25}$') PRIMARY KEY,
    salt        bytea NOT NULL CHECK (octet_length(salt) = 16),
    mac         bytea CHECK (octet_length(mac) = 32) NOT NULL,
    mac_key     text NOT NULL CHECK (mac_key <> ''),
    state       text NOT NULL CHECK (state IN ('active', 'locked', 'ended')),
    tries       smallint NOT NULL CHECK (tries BETWEEN 0 AND 5),
    last_try_at timestamptz,
    wait_until  timestamptz,
    round       bigint NOT NULL CHECK (round > 0),
    pin_set     timestamptz NOT NULL,
    pin_way     text CHECK (pin_way IN ('first', 'changed', 'recovered')) NOT NULL,
    CHECK (wait_until IS NULL OR (state = 'active' AND tries > 0 AND wait_until > last_try_at)),
    CHECK (state <> 'locked' OR tries >= 3),
    CHECK (tries = 0 OR last_try_at IS NOT NULL)
);

CREATE TABLE pin.history (
    party_id text CHECK (party_id ~ '^pty_[0-7][0-9a-hjkmnp-tv-z]{25}$') NOT NULL REFERENCES pin.verifier,
    pin_set  timestamptz NOT NULL,
    salt     bytea NOT NULL CHECK (octet_length(salt) = 16),
    mac      bytea CHECK (octet_length(mac) = 32) NOT NULL,
    mac_key  text NOT NULL CHECK (mac_key <> ''),
    PRIMARY KEY (party_id, pin_set)
);

-- What became of a call that opens envelopes, under the idempotency key of the caller.
CREATE TABLE pin.answer (
    call          text NOT NULL CHECK (call IN ('check_pin', 'set_pin')),
    key           text NOT NULL
                  CHECK (key ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'),
    request       bytea CHECK (octet_length(request) = 32) NOT NULL,
    party_id      text CHECK (party_id ~ '^pty_[0-7][0-9a-hjkmnp-tv-z]{25}$') NOT NULL,
    channel       text NOT NULL CHECK (channel IN ('app', 'ussd')),
    device        text NOT NULL CHECK (device <> ''),
    state         text NOT NULL
                  CHECK (state IN ('begun', 'counted', 'taken_back', 'right', 'done')),
    matched       boolean,
    round         bigint,
    try           smallint CHECK (try BETWEEN 1 AND 5),
    typed_at      timestamptz NOT NULL,
    begun_at      timestamptz NOT NULL,
    refusal       text CHECK (refusal IN ('wait', 'locked', 'too_weak', 'used_before',
                                          'envelope_invalid', 'wrong', 'entries_differ')),
    refusal_left  smallint CHECK (refusal_left BETWEEN 0 AND 5),
    refusal_until timestamptz,
    pin_set       timestamptz,
    pin_way       text CHECK (pin_way IN ('first', 'changed', 'recovered')),
    proof_id      text CHECK (proof_id <> ''),
    proof_at      timestamptz,
    proof         text CHECK (proof <> ''),
    PRIMARY KEY (call, key),
    CHECK ((round IS NULL) = (try IS NULL)),
    CHECK (state NOT IN ('counted', 'taken_back') OR (round IS NOT NULL AND matched IS NULL)),
    CHECK ((state IN ('right', 'done')) = (refusal IS NOT NULL OR pin_set IS NOT NULL)),
    CHECK (refusal IS NULL OR (state = 'done' AND pin_set IS NULL AND proof_id IS NULL)),
    CHECK ((refusal = 'wrong') = (refusal_left IS NOT NULL)),
    CHECK ((refusal = 'wait') = (refusal_until IS NOT NULL)),
    CHECK ((pin_set IS NULL) = (pin_way IS NULL)),
    CHECK ((proof_id IS NULL) = (proof_at IS NULL)),
    CHECK (state <> 'right' OR proof_id IS NOT NULL),
    CHECK (state <> 'right' OR proof IS NULL),
    CHECK (state <> 'done' OR (proof IS NULL) = (proof_id IS NULL)),
    CHECK (call <> 'check_pin' OR pin_set IS NULL OR matched)
);
CREATE INDEX answer_of_person ON pin.answer (party_id, round);
CREATE INDEX answer_by_age ON pin.answer (begun_at);

CREATE TABLE pin.one_time_number (
    hash        bytea CHECK (octet_length(hash) = 32) PRIMARY KEY,
    party_id    text CHECK (party_id ~ '^pty_[0-7][0-9a-hjkmnp-tv-z]{25}$'),
    purpose     text NOT NULL CHECK (purpose IN ('approve', 'change', 'sign_in', 'view')),
    signed_hash bytea CHECK (octet_length(signed_hash) = 32) NOT NULL,
    ends_at     timestamptz NOT NULL,
    used_by     text CHECK (used_by <> '')
);
CREATE INDEX one_time_number_by_age ON pin.one_time_number (ends_at);

CREATE TABLE pin.known_phone (
    party_id     text CHECK (party_id ~ '^pty_[0-7][0-9a-hjkmnp-tv-z]{25}$') NOT NULL,
    phone_key    bytea CHECK (octet_length(phone_key) = 32) NOT NULL,
    approval_key bytea CHECK (octet_length(approval_key) = 32),
    device_id    text NOT NULL CHECK (device_id <> ''),
    since        timestamptz NOT NULL,
    first        boolean NOT NULL,
    ended_at     timestamptz,
    PRIMARY KEY (party_id, phone_key),
    CHECK (approval_key IS DISTINCT FROM phone_key)
);

CREATE TABLE pin.expected (
    party_id    text CHECK (party_id ~ '^pty_[0-7][0-9a-hjkmnp-tv-z]{25}$') PRIMARY KEY,
    guardian_id text CHECK (guardian_id ~ '^pty_[0-7][0-9a-hjkmnp-tv-z]{25}$') CHECK (guardian_id <> party_id),
    since       timestamptz NOT NULL
);

-- Without a person only as the trace of a stop that arrived before the start.
CREATE TABLE pin.recovery (
    approval_id text CHECK (approval_id ~ '^apr_[0-7][0-9a-hjkmnp-tv-z]{25}$') PRIMARY KEY,
    party_id    text CHECK (party_id ~ '^pty_[0-7][0-9a-hjkmnp-tv-z]{25}$'),
    started_at  timestamptz,
    wait_until  timestamptz,
    expires_at  timestamptz,
    result      text CHECK (result IN ('completed', 'stopped')),
    ended_at    timestamptz,
    CHECK (party_id IS NOT NULL OR result = 'stopped'),
    CHECK ((result IS NULL) = (ended_at IS NULL)),
    CHECK (result IS NOT NULL
        OR (started_at < wait_until AND wait_until < expires_at) IS TRUE)
);
CREATE UNIQUE INDEX recovery_open ON pin.recovery (party_id) WHERE result IS NULL;

-- Proofs and statements that have counted once, by their hash.
CREATE TABLE pin.used_proof (
    hash     bytea CHECK (octet_length(hash) = 32) PRIMARY KEY,
    party_id text CHECK (party_id ~ '^pty_[0-7][0-9a-hjkmnp-tv-z]{25}$') NOT NULL,
    used_at  timestamptz NOT NULL
);

-- Reports to the guard, kept until it has confirmed them.
CREATE TABLE pin.report (
    party_id     text CHECK (party_id ~ '^pty_[0-7][0-9a-hjkmnp-tv-z]{25}$') NOT NULL,
    pin_set      timestamptz NOT NULL,
    pin_way      text CHECK (pin_way IN ('first', 'changed', 'recovered')) NOT NULL,
    sent         integer NOT NULL CHECK (sent >= 0),
    next_at      timestamptz NOT NULL,
    confirmed_at timestamptz,
    PRIMARY KEY (party_id, pin_set)
);
CREATE INDEX report_open ON pin.report (next_at) WHERE confirmed_at IS NULL;

-- What the tap of the watch reads at once.
CREATE TABLE pin.signal (
    number   bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind     text NOT NULL CHECK (kind IN ('pin_changed', 'pin_locked', 'envelope_refused',
                                           'enrolment_refused', 'recovery_proof_refused')),
    party_id text CHECK (party_id ~ '^pty_[0-7][0-9a-hjkmnp-tv-z]{25}$') NOT NULL,
    at       timestamptz NOT NULL
);

-- A number is used once, and for what it was given out.
CREATE FUNCTION pin.keep_number() RETURNS trigger
    LANGUAGE plpgsql SET search_path = pg_catalog
AS $$
BEGIN
    IF OLD.used_by IS NOT NULL OR NEW.used_by IS NULL THEN
        RAISE EXCEPTION 'a one-time number is used once' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER keep_number BEFORE UPDATE ON pin.one_time_number
    FOR EACH ROW EXECUTE FUNCTION pin.keep_number();

-- An answer goes only forward and is final when it is done.
CREATE FUNCTION pin.keep_answer() RETURNS trigger
    LANGUAGE plpgsql SET search_path = pg_catalog
AS $$
BEGIN
    IF (OLD.state, NEW.state) NOT IN (
        ('begun', 'right'), ('begun', 'done'),
        ('counted', 'taken_back'), ('counted', 'right'), ('counted', 'done'),
        ('taken_back', 'counted'), ('taken_back', 'done'),
        ('right', 'right'), ('right', 'done'))
        OR (OLD.matched IS NOT NULL AND NEW.matched IS DISTINCT FROM OLD.matched)
        OR (OLD.pin_set IS NOT NULL
            AND (NEW.pin_set, NEW.pin_way) IS DISTINCT FROM (OLD.pin_set, OLD.pin_way))
    THEN
        RAISE EXCEPTION 'an answer goes only forward' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER keep_answer BEFORE UPDATE ON pin.answer
    FOR EACH ROW EXECUTE FUNCTION pin.keep_answer();

-- The counter rises by one for an attempt, falls by one for an attempt that was taken back, and
-- begins again only with a PIN that was right or is new.
-- An attempt of the present count stays: with it gone, the count could be taken back.
CREATE FUNCTION pin.keep_attempt() RETURNS trigger
    LANGUAGE plpgsql SET search_path = pg_catalog
AS $$
BEGIN
    IF (OLD.state = 'counted' OR OLD.matched IS FALSE) AND EXISTS (
        SELECT FROM pin.verifier WHERE party_id = OLD.party_id AND round = OLD.round) THEN
        RAISE EXCEPTION 'an attempt of the count stays' USING ERRCODE = 'check_violation';
    END IF;
    RETURN OLD;
END
$$;

CREATE TRIGGER keep_attempt BEFORE DELETE ON pin.answer
    FOR EACH ROW EXECUTE FUNCTION pin.keep_attempt();

CREATE FUNCTION pin.keep_count() RETURNS trigger
    LANGUAGE plpgsql SET search_path = pg_catalog
AS $$
DECLARE
    is_new boolean := NEW.pin_set > OLD.pin_set;
BEGIN
    IF NEW.pin_set < OLD.pin_set
        OR (NOT is_new AND (NEW.salt, NEW.pin_way) IS DISTINCT FROM (OLD.salt, OLD.pin_way)) THEN
        RAISE EXCEPTION 'a PIN is replaced only by a later one' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.round = OLD.round + 1 THEN
        IF NEW.tries <> 0 OR NEW.state <> 'active' OR NOT (is_new OR EXISTS (
            SELECT FROM pin.answer
            WHERE party_id = OLD.party_id AND round = OLD.round AND matched)) THEN
            RAISE EXCEPTION 'only a right or a new PIN ends the count'
                USING ERRCODE = 'check_violation';
        END IF;
    ELSIF NEW.round <> OLD.round OR is_new THEN
        RAISE EXCEPTION 'a round follows the one before' USING ERRCODE = 'check_violation';
    ELSIF NEW.tries = OLD.tries + 1 THEN
        IF OLD.state <> 'active'
            OR (OLD.wait_until IS NOT NULL AND NEW.last_try_at < OLD.wait_until) THEN
            RAISE EXCEPTION 'no attempt while the PIN waits or is locked'
                USING ERRCODE = 'check_violation';
        END IF;
    ELSIF NEW.tries = OLD.tries - 1 THEN
        IF OLD.state = 'ended' OR NEW.state = 'ended' THEN
            RAISE EXCEPTION 'an ended PIN stays ended' USING ERRCODE = 'check_violation';
        END IF;
        -- Only an attempt in flight is taken back, and never below what was found wrong.
        IF NOT (SELECT count(*) FILTER (WHERE state = 'counted') > 0
                    AND NEW.tries >= count(*) FILTER (WHERE state = 'counted' OR NOT matched) - 1
                FROM pin.answer
                WHERE party_id = OLD.party_id AND round = OLD.round) THEN
            RAISE EXCEPTION 'only an attempt in flight is taken back'
                USING ERRCODE = 'check_violation';
        END IF;
    ELSIF NEW.tries <> OLD.tries
        OR (NEW.state <> OLD.state AND NEW.state <> 'ended')
        OR (NEW.state <> 'ended' AND NEW.wait_until IS DISTINCT FROM OLD.wait_until) THEN
        RAISE EXCEPTION 'the count changes only with an attempt' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER keep_count BEFORE UPDATE ON pin.verifier
    FOR EACH ROW EXECUTE FUNCTION pin.keep_count();

-- At least the three latest PINs stay known, the present one among them.
CREATE FUNCTION pin.keep_history() RETURNS trigger
    LANGUAGE plpgsql SET search_path = pg_catalog
AS $$
BEGIN
    IF (SELECT count(*) FROM pin.history
        WHERE party_id = OLD.party_id AND pin_set > OLD.pin_set) < 3 THEN
        RAISE EXCEPTION 'the latest PINs stay known' USING ERRCODE = 'check_violation';
    END IF;
    RETURN OLD;
END
$$;
CREATE TRIGGER keep_history BEFORE DELETE ON pin.history
    FOR EACH ROW EXECUTE FUNCTION pin.keep_history();

-- What has ended never comes back under its old name.
CREATE FUNCTION pin.keep_recovery() RETURNS trigger
    LANGUAGE plpgsql SET search_path = pg_catalog
AS $$
BEGIN
    IF OLD.result IS NOT NULL OR NEW.result IS NULL THEN
        RAISE EXCEPTION 'a recovery ends once' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
CREATE TRIGGER keep_recovery BEFORE UPDATE ON pin.recovery
    FOR EACH ROW EXECUTE FUNCTION pin.keep_recovery();

REVOKE ALL ON ALL TABLES IN SCHEMA pin FROM PUBLIC;
REVOKE ALL ON ALL FUNCTIONS IN SCHEMA pin FROM PUBLIC;
GRANT EXECUTE ON FUNCTION pin.lock_person(text) TO wallet_pin;
GRANT SELECT, INSERT ON pin.verifier, pin.history, pin.answer, pin.one_time_number,
    pin.known_phone, pin.expected, pin.recovery, pin.used_proof, pin.report TO wallet_pin;
GRANT INSERT ON pin.signal TO wallet_pin;
GRANT DELETE ON pin.history, pin.answer, pin.one_time_number TO wallet_pin;
GRANT UPDATE (salt, mac, mac_key, state, tries, last_try_at, wait_until, round, pin_set, pin_way)
    ON pin.verifier TO wallet_pin;
GRANT UPDATE (state, matched, round, try, refusal, refusal_left, refusal_until, pin_set, pin_way,
    proof_id, proof_at, proof) ON pin.answer TO wallet_pin;
GRANT UPDATE (used_by) ON pin.one_time_number TO wallet_pin;
GRANT UPDATE (approval_key, device_id, since, first, ended_at) ON pin.known_phone TO wallet_pin;
GRANT UPDATE (result, ended_at) ON pin.recovery TO wallet_pin;
GRANT UPDATE (sent, next_at, confirmed_at) ON pin.report TO wallet_pin;
