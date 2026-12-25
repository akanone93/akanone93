-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Schema and roles. Each table that follows is registered with kit.keep, which
-- gives the rights of the roles; rules that protect money are constraints here.

SELECT kit.add_module('trust');
SELECT kit.add_part('trust', '{trust}', '{}');

-- One row per party: the emergency stop and, while one is running, its lift.
CREATE TABLE trust.protection (
    cause_id uuid NOT NULL,
    party_id uuid PRIMARY KEY,
    stop_state text NOT NULL DEFAULT 'none' CHECK (stop_state IN ('none', 'active', 'lifting')),
    stop_no bigint NOT NULL DEFAULT 0,
    stop_by text CHECK (stop_by IN ('person', 'helper', 'guardian', 'company', 'staff', 'software')),
    stop_channel text,
    stop_reason text CHECK (stop_reason IN
        ('phone_lost', 'payment_unknown', 'code_told', 'pressure', 'other')),
    stop_device uuid,
    stop_session uuid,
    stop_at timestamptz,
    undo_until timestamptz,
    order_id uuid,
    stop_order bytea,
    lift_no bigint NOT NULL DEFAULT 0,
    lift_way text CHECK (lift_way IN ('undo', 'own_phone', 'own_phone_face', 'branch')),
    lift_at timestamptz,
    lift_person uuid,
    lift_device uuid,
    lift_approval uuid,
    lift_strength text CHECK (lift_strength IN ('approve', 'approve_plus')),
    lift_content text,
    lift_session uuid,
    lift_face text,
    lift_staff uuid,
    lift_second uuid,
    lift_sent_at timestamptz,
    lift_risk_ok boolean NOT NULL DEFAULT false,
    lift_watch_ok boolean NOT NULL DEFAULT false,
    lift_tries integer NOT NULL DEFAULT 0,
    lift_next_at timestamptz,
    -- Until then a call of a lift may still arrive, so no stop step counts as done.
    unsettled_until timestamptz,
    CHECK ((stop_state = 'none') = (stop_at IS NULL)),
    CHECK (stop_state = 'none' OR (stop_by IS NOT NULL AND stop_reason IS NOT NULL
        AND stop_channel IS NOT NULL)),
    CHECK ((stop_state = 'lifting') = (lift_way IS NOT NULL)),
    CHECK ((lift_way IS NULL) = (lift_at IS NULL)),
    -- The evidence of a lift belongs to its way.
    CHECK (lift_way IS DISTINCT FROM 'branch' OR (lift_staff IS NOT NULL
        AND lift_second IS NOT NULL AND lift_staff <> lift_second)),
    CHECK (lift_way IS DISTINCT FROM 'undo' OR (lift_approval IS NOT NULL
        AND lift_content IS NOT NULL AND lift_device IS NOT NULL
        AND lift_device IS NOT DISTINCT FROM stop_device)),
    CHECK (lift_way NOT IN ('own_phone', 'own_phone_face') OR (lift_approval IS NOT NULL
        AND lift_content IS NOT NULL AND lift_device IS NOT NULL AND lift_person IS NOT NULL
        AND lift_strength IS NOT DISTINCT FROM 'approve_plus')),
    CHECK (lift_way IS DISTINCT FROM 'own_phone_face' OR lift_face IS NOT NULL));
CREATE INDEX protection_lifting ON trust.protection (lift_tries, lift_next_at)
    WHERE stop_state = 'lifting';
SELECT kit.keep('trust.protection', 'state');

-- The states of the emergency stop; every other change is refused, whoever asks.
CREATE FUNCTION trust.guard_protection() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    stop_same boolean;
    lift_same boolean;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.stop_state <> 'none' OR NEW.stop_no <> 0 THEN
            RAISE EXCEPTION 'a protection begins without a stop' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.party_id <> OLD.party_id THEN
        RAISE EXCEPTION 'whose a stop is stays' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.stop_state <> 'none' AND NEW.unsettled_until IS DISTINCT FROM OLD.unsettled_until
        AND OLD.unsettled_until IS NOT NULL
        AND (NEW.unsettled_until IS NULL
            OR NEW.unsettled_until < least(OLD.unsettled_until, transaction_timestamp())) THEN
        RAISE EXCEPTION 'a call of a lift may still arrive' USING ERRCODE = 'WC003';
    END IF;
    stop_same := (NEW.stop_no, NEW.stop_by, NEW.stop_channel, NEW.stop_reason, NEW.stop_device,
        NEW.stop_session, NEW.stop_at, NEW.undo_until) IS NOT DISTINCT FROM (OLD.stop_no,
        OLD.stop_by, OLD.stop_channel, OLD.stop_reason, OLD.stop_device, OLD.stop_session,
        OLD.stop_at, OLD.undo_until);
    lift_same := (NEW.lift_no, NEW.lift_way, NEW.lift_at, NEW.lift_person, NEW.lift_device,
        NEW.lift_approval, NEW.lift_strength, NEW.lift_content, NEW.lift_session, NEW.lift_face,
        NEW.lift_staff, NEW.lift_second) IS NOT DISTINCT FROM (OLD.lift_no, OLD.lift_way,
        OLD.lift_at, OLD.lift_person, OLD.lift_device, OLD.lift_approval, OLD.lift_strength,
        OLD.lift_content, OLD.lift_session, OLD.lift_face, OLD.lift_staff, OLD.lift_second);
    IF OLD.stop_state = 'none' AND NEW.stop_state = 'active' THEN
        IF NEW.stop_no <> OLD.stop_no + 1 OR NEW.lift_no <> OLD.lift_no THEN
            RAISE EXCEPTION 'each stop has the next number' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.stop_state = 'none' AND NEW.stop_state = 'none' THEN
        IF NEW.stop_no <> OLD.stop_no THEN
            RAISE EXCEPTION 'each stop has the next number' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.stop_state = 'active' AND NEW.stop_state = 'lifting' THEN
        IF NOT stop_same OR NEW.lift_no <> OLD.lift_no + 1 OR NEW.lift_sent_at IS NOT NULL
            OR NEW.lift_risk_ok OR NEW.lift_watch_ok THEN
            RAISE EXCEPTION 'a lift begins with its evidence' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.lift_way = 'undo' AND (OLD.undo_until IS NULL
            OR transaction_timestamp() > OLD.undo_until) THEN
            RAISE EXCEPTION 'the time to take a stop back is over' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.stop_state = 'lifting' AND NEW.stop_state = 'none' THEN
        IF NEW.stop_no <> OLD.stop_no OR NEW.lift_no <> OLD.lift_no
            OR OLD.lift_sent_at IS NULL OR transaction_timestamp() < OLD.lift_at
            OR NOT (NEW.lift_risk_ok AND NEW.lift_watch_ok) THEN
            RAISE EXCEPTION 'a lift ends after its time, with the answers of risk and watch'
                USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.stop_state = 'lifting' AND NEW.stop_state = 'active' THEN
        IF NOT stop_same THEN
            RAISE EXCEPTION 'a kept stop stays the same stop' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.stop_state = NEW.stop_state THEN
        IF NOT stop_same OR NOT lift_same THEN
            RAISE EXCEPTION 'a stop and a lift do not change' USING ERRCODE = 'WC003';
        END IF;
    ELSE
        RAISE EXCEPTION 'no way from % to %', OLD.stop_state, NEW.stop_state
            USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_protection BEFORE INSERT OR UPDATE ON trust.protection
    FOR EACH ROW EXECUTE FUNCTION trust.guard_protection();

-- One row per stop and step.
CREATE TABLE trust.stop_step (
    cause_id uuid NOT NULL,
    party_id uuid NOT NULL REFERENCES trust.protection,
    stop_no bigint NOT NULL,
    step text NOT NULL CHECK (step IN
        ('payments', 'exits', 'sessions', 'cards', 'waiting', 'message')),
    state text NOT NULL DEFAULT 'repeating' CHECK (state IN ('done', 'repeating', 'not_needed')),
    done_at timestamptz,
    count integer NOT NULL DEFAULT 0,
    next_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    -- When the call that got the answer was sent.
    sent_at timestamptz,
    -- False once the stop has ended: nothing is sent for it any more.
    live boolean NOT NULL DEFAULT true,
    PRIMARY KEY (party_id, stop_no, step),
    CHECK ((state = 'repeating') = (done_at IS NULL)),
    CHECK (state <> 'not_needed' OR step NOT IN ('payments', 'exits')));
CREATE INDEX stop_step_due ON trust.stop_step (count, next_at)
    WHERE state = 'repeating' AND live;
SELECT kit.keep('trust.stop_step', 'state');

-- An answer to a call that was sent while a lift could still arrive does not count.
CREATE FUNCTION trust.guard_step() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    unsettled timestamptz;
BEGIN
    IF NEW.state = 'done' AND OLD.state <> 'done' AND NEW.step IN ('payments', 'exits') THEN
        SELECT p.unsettled_until INTO unsettled FROM trust.protection AS p
            WHERE p.party_id = NEW.party_id;
        IF unsettled IS NOT NULL AND (NEW.sent_at IS NULL OR NEW.sent_at < unsettled) THEN
            NEW.state := 'repeating';
            NEW.done_at := NULL;
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_step BEFORE UPDATE ON trust.stop_step
    FOR EACH ROW EXECUTE FUNCTION trust.guard_step();

-- A stop that is kept after its lift was sent is sent again; an ended stop sends nothing.
CREATE FUNCTION trust.follow_protection() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.stop_state = 'lifting' AND NEW.stop_state = 'active' AND OLD.lift_sent_at IS NOT NULL THEN
        UPDATE trust.stop_step SET state = 'repeating', done_at = NULL, sent_at = NULL, count = 0,
            next_at = transaction_timestamp()
            WHERE party_id = NEW.party_id AND stop_no = NEW.stop_no
            AND step IN ('payments', 'exits');
    ELSIF OLD.stop_state <> 'none' AND NEW.stop_state = 'none' THEN
        UPDATE trust.stop_step SET live = false
            WHERE party_id = NEW.party_id AND stop_no = NEW.stop_no;
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER follow_protection AFTER UPDATE ON trust.protection
    FOR EACH ROW EXECUTE FUNCTION trust.follow_protection();

-- The stop code: only a keyed hash.
CREATE TABLE trust.stop_code (
    cause_id uuid NOT NULL,
    party_id uuid PRIMARY KEY,
    code_mac bytea CHECK (octet_length(code_mac) = 32),
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    last_used_at timestamptz);
SELECT kit.keep('trust.stop_code', 'state');

-- Attempts of helpers for one number, for numbers of customers and of nobody alike.
CREATE TABLE trust.helper_try (
    cause_id uuid NOT NULL,
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    number_mac bytea NOT NULL,
    wrong boolean NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp());
CREATE INDEX helper_try_wrong ON trust.helper_try (number_mac, at) WHERE wrong;
SELECT kit.keep('trust.helper_try', 'history');

-- Stops without a signed request, by their source.
CREATE TABLE trust.unsigned_stop (
    cause_id uuid NOT NULL,
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    source_mac bytea NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp());
CREATE INDEX unsigned_stop_source ON trust.unsigned_stop (source_mac, at);
SELECT kit.keep('trust.unsigned_stop', 'history');

-- A confirmation is used once.
CREATE TABLE trust.used_approval (
    cause_id uuid NOT NULL,
    approval_id uuid PRIMARY KEY,
    purpose text NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp());
SELECT kit.keep('trust.used_approval', 'history');

-- Points of the overview that a person has put off.
CREATE TABLE trust.put_off (
    cause_id uuid NOT NULL,
    party_id uuid NOT NULL,
    point text NOT NULL CHECK (point IN ('biometry', 'second_proof', 'pin', 'old_phones',
        'stop_code', 'message_address', 'notifications', 'system_outdated', 'partners',
        'limits')),
    until timestamptz NOT NULL CHECK (until <= transaction_timestamp() + interval '90 days'),
    PRIMARY KEY (party_id, point));
SELECT kit.keep('trust.put_off', 'state');

-- The first answer to each key. Without an answer the operation is still running.
CREATE TABLE trust.request (
    cause_id uuid NOT NULL,
    caller text NOT NULL,
    operation text NOT NULL,
    key uuid NOT NULL,
    content bytea NOT NULL,
    answer bytea,
    claimed_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    PRIMARY KEY (caller, operation, key));
SELECT kit.keep('trust.request', 'state');

CREATE FUNCTION trust.take_key(
    p_caller text, p_operation text, p_key uuid, p_content bytea,
    OUT outcome text, OUT first_answer bytea
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found trust.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7601, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM trust.request AS r WHERE r.caller = p_caller
        AND r.operation = p_operation AND r.key = p_key;
    IF found.key IS NULL THEN
        INSERT INTO trust.request (caller, operation, key, content)
            VALUES (p_caller, p_operation, p_key, p_content);
        outcome := 'NEW';
    ELSIF found.content <> p_content THEN
        outcome := 'KEY_REUSED';
    ELSIF found.answer IS NOT NULL THEN
        outcome := 'SAME';
        first_answer := found.answer;
    ELSIF found.claimed_at > transaction_timestamp() - interval '30 seconds' THEN
        outcome := 'RUNNING';
    ELSE
        UPDATE trust.request SET claimed_at = transaction_timestamp() WHERE caller = p_caller
            AND operation = p_operation AND key = p_key;
        outcome := 'NEW';
    END IF;
END;
$$;
GRANT EXECUTE ON FUNCTION trust.take_key(text, text, uuid, bytea) TO trust_write;
