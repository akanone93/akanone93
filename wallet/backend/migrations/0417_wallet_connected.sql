-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Connected mode (WAL-022, WAL-024 to WAL-029): the record of every call before it is made, the
-- holds at the provider with their statements, and the last balances. Only functions write here.

CREATE TABLE wallet.remote_wallet (
    wallet_id uuid PRIMARY KEY REFERENCES wallet.wallet (id),
    wallet_ref text NOT NULL UNIQUE CHECK (length(wallet_ref) BETWEEN 1 AND 64),
    cause_id uuid NOT NULL
);
SELECT kit.keep('wallet.remote_wallet', 'history');

CREATE TABLE wallet.movement_run (
    movement_id uuid PRIMARY KEY,
    content_hash bytea NOT NULL CHECK (length(content_hash) = 32),
    state text NOT NULL CHECK (state IN ('in_progress', 'completed', 'failed')),
    end_code text CHECK (end_code ~ '^[A-Z0-9_-]{1,40}$'),
    cause_id uuid NOT NULL
);
SELECT kit.keep('wallet.movement_run', 'state');

CREATE TABLE wallet.posting_step (
    subject uuid NOT NULL,
    no integer NOT NULL CHECK (no BETWEEN 1 AND 10000),
    key uuid NOT NULL UNIQUE,
    operation text NOT NULL CHECK (operation IN
        ('open', 'hold', 'release', 'outside', 'capture', 'post', 'reverse', 'prolong')),
    content_hash bytea NOT NULL CHECK (length(content_hash) = 32),
    state text NOT NULL DEFAULT 'recorded'
        CHECK (state IN ('recorded', 'sent', 'done', 'refused', 'unknown')),
    permit_hash bytea CHECK (length(permit_hash) = 32),
    provider_posting_ref text CHECK (length(provider_posting_ref) BETWEEN 1 AND 64),
    booked_at timestamptz,
    parked boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL,
    PRIMARY KEY (subject, no),
    -- Nothing leaves towards the provider's books without a permit of the guard (WAL-028).
    CONSTRAINT step_permit CHECK (operation NOT IN ('capture', 'post', 'reverse')
        OR state IN ('recorded', 'refused') OR permit_hash IS NOT NULL),
    CONSTRAINT step_parked CHECK (NOT parked OR (operation = 'post' AND state = 'refused'))
);
SELECT kit.keep('wallet.posting_step', 'state');

CREATE TABLE wallet.remote_hold (
    movement_id uuid PRIMARY KEY,
    wallet_id uuid NOT NULL REFERENCES wallet.wallet (id),
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    expires_at timestamptz NOT NULL,
    provider_hold_ref text CHECK (length(provider_hold_ref) BETWEEN 1 AND 64),
    statement_hash bytea CHECK (length(statement_hash) = 32),
    state text NOT NULL CHECK (state IN ('asked', 'active', 'used', 'released')),
    told_at timestamptz,
    cause_id uuid NOT NULL,
    -- A hold counts only with its signed statement (WAL-025).
    CONSTRAINT remote_hold_proven CHECK (state NOT IN ('active', 'used')
        OR (provider_hold_ref IS NOT NULL AND statement_hash IS NOT NULL))
);
CREATE INDEX remote_hold_due ON wallet.remote_hold (expires_at) WHERE state = 'active';
SELECT kit.keep('wallet.remote_hold', 'state');

CREATE TABLE wallet.last_balance (
    wallet_id uuid PRIMARY KEY REFERENCES wallet.wallet (id),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    booked bigint NOT NULL,
    available bigint NOT NULL,
    as_of timestamptz NOT NULL,
    read_at timestamptz NOT NULL,
    cause_id uuid NOT NULL
);
CREATE INDEX last_balance_read ON wallet.last_balance (read_at);
SELECT kit.keep('wallet.last_balance', 'state');

CREATE FUNCTION wallet.run_begin(p_movement uuid, p_content text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE r wallet.movement_run;
BEGIN
    INSERT INTO wallet.movement_run (movement_id, content_hash, state)
        VALUES (p_movement, sha256(convert_to(p_content, 'UTF8')), 'in_progress')
        ON CONFLICT DO NOTHING;
    IF FOUND THEN
        RETURN 'new';
    END IF;
    SELECT * INTO r FROM wallet.movement_run WHERE movement_id = p_movement FOR UPDATE;
    IF r.content_hash <> sha256(convert_to(p_content, 'UTF8')) THEN
        RETURN 'other';
    END IF;
    RETURN r.state || coalesce(':' || r.end_code, '');
END;
$$;

-- A movement whose money may have moved never ends as failed, and completes only when every
-- step is settled and every refused posting stands aside (WAL-029).
CREATE FUNCTION wallet.run_end(p_movement uuid, p_state text, p_code text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM wallet.movement_run WHERE movement_id = p_movement
        AND state = 'in_progress' FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'ended';
    END IF;
    IF p_state = 'failed' AND EXISTS (SELECT FROM wallet.posting_step AS s
        WHERE s.subject = p_movement AND s.operation IN ('outside', 'capture', 'post', 'reverse')
            AND s.state IN ('sent', 'done', 'unknown'))
    THEN
        RETURN 'moved';
    END IF;
    IF p_state = 'completed' AND EXISTS (SELECT FROM wallet.posting_step AS s
        WHERE s.subject = p_movement AND s.operation IN ('outside', 'capture', 'post', 'reverse')
            AND s.state <> 'done' AND NOT s.parked)
    THEN
        RETURN 'open';
    END IF;
    UPDATE wallet.movement_run SET state = p_state, end_code = p_code
        WHERE movement_id = p_movement;
    RETURN 'done';
END;
$$;

-- The record before the call (WAL-024): one key for each step, for ever.
CREATE FUNCTION wallet.step_record(
    p_subject uuid, p_no integer, p_key uuid, p_operation text, p_content text,
    OUT outcome text, OUT key uuid, OUT state text, OUT ref text, OUT booked bigint)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE s wallet.posting_step;
BEGIN
    INSERT INTO wallet.posting_step (subject, no, key, operation, content_hash)
        VALUES (p_subject, p_no, p_key, p_operation, sha256(convert_to(p_content, 'UTF8')))
        ON CONFLICT (subject, no) DO NOTHING;
    SELECT * INTO s FROM wallet.posting_step AS x
        WHERE x.subject = p_subject AND x.no = p_no FOR UPDATE;
    outcome := CASE WHEN s.operation = p_operation
        AND s.content_hash = sha256(convert_to(p_content, 'UTF8')) THEN 'same' ELSE 'other' END;
    key := s.key;
    state := CASE WHEN s.state = 'refused' AND s.permit_hash IS NULL
        AND s.operation IN ('capture', 'post', 'reverse') THEN 'denied' ELSE s.state END;
    ref := s.provider_posting_ref;
    booked := (extract(epoch FROM s.booked_at) * 1000)::bigint;
END;
$$;

CREATE FUNCTION wallet.step_move(
    p_subject uuid, p_no integer, p_to text, p_permit bytea, p_ref text, p_booked bigint)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE wallet.posting_step SET state = p_to,
            permit_hash = coalesce(p_permit, permit_hash),
            provider_posting_ref = coalesce(p_ref, provider_posting_ref),
            booked_at = coalesce(to_timestamp(p_booked / 1000.0), booked_at)
        WHERE subject = p_subject AND no = p_no AND (
            (state = 'recorded' AND p_to IN ('sent', 'refused'))
            OR (state IN ('sent', 'unknown') AND p_to IN ('sent', 'done', 'refused', 'unknown')));
    RETURN CASE WHEN FOUND THEN 'done' ELSE 'final' END;
END;
$$;

CREATE FUNCTION wallet.step_park(p_subject uuid, p_no integer) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE wallet.posting_step SET parked = true
        WHERE subject = p_subject AND no = p_no AND operation = 'post' AND state = 'refused';
    RETURN CASE WHEN FOUND THEN 'done' ELSE 'no' END;
END;
$$;

-- The number of the prolonging that is still open, or of a new one.
CREATE FUNCTION wallet.step_next(p_subject uuid) RETURNS integer
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(
        (SELECT min(no) FROM wallet.posting_step WHERE subject = p_subject
            AND operation = 'prolong' AND state IN ('recorded', 'sent', 'unknown')),
        (SELECT greatest(coalesce(max(no), 0), 99) + 1 FROM wallet.posting_step
            WHERE subject = p_subject));
$$;

CREATE FUNCTION wallet.hold_ask(
    p_movement uuid, p_wallet uuid, p_amount bigint, p_currency text, p_expires bigint)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO wallet.remote_hold (movement_id, wallet_id, amount, currency, expires_at, state)
        VALUES (p_movement, p_wallet, p_amount, p_currency, to_timestamp(p_expires / 1000.0),
            'asked') ON CONFLICT DO NOTHING;
    RETURN 'done';
END;
$$;

-- With a statement the hold is active; without one it only keeps its reference.
CREATE FUNCTION wallet.hold_answer(
    p_movement uuid, p_ref text, p_statement bytea, p_expires bigint)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE wallet.remote_hold SET provider_hold_ref = p_ref,
            statement_hash = coalesce(sha256(p_statement), statement_hash),
            state = CASE WHEN p_statement IS NULL THEN state ELSE 'active' END,
            expires_at = CASE WHEN p_statement IS NULL THEN expires_at
                ELSE to_timestamp(p_expires / 1000.0) END,
            told_at = CASE WHEN p_statement IS NULL THEN told_at END
        WHERE movement_id = p_movement AND state IN ('asked', 'active');
    RETURN CASE WHEN FOUND THEN 'done' ELSE 'no' END;
END;
$$;

CREATE FUNCTION wallet.hold_move(p_movement uuid, p_to text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF p_to = 'told' THEN
        UPDATE wallet.remote_hold SET told_at = clock_timestamp() WHERE movement_id = p_movement;
    ELSE
        UPDATE wallet.remote_hold SET state = p_to WHERE movement_id = p_movement
            AND p_to IN ('used', 'released') AND state IN ('asked', 'active');
    END IF;
    RETURN CASE WHEN FOUND THEN 'done' ELSE 'no' END;
END;
$$;

CREATE FUNCTION wallet.tie_remote(p_wallet uuid, p_ref text) RETURNS text
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO wallet.remote_wallet (wallet_id, wallet_ref) VALUES (p_wallet, p_ref)
        ON CONFLICT (wallet_id) DO NOTHING;
    SELECT wallet_ref FROM wallet.remote_wallet WHERE wallet_id = p_wallet;
$$;

-- True when the provider states another balance than the last one, and a later one (WAL-027).
CREATE FUNCTION wallet.note_balance(
    p_wallet uuid, p_currency text, p_booked bigint, p_available bigint, p_as_of bigint,
    p_now bigint)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    b wallet.last_balance;
    at timestamptz := to_timestamp(p_as_of / 1000.0);
BEGIN
    INSERT INTO wallet.last_balance (wallet_id, currency, booked, available, as_of, read_at)
        VALUES (p_wallet, p_currency, p_booked, p_available, at, to_timestamp(p_now / 1000.0))
        ON CONFLICT DO NOTHING;
    IF FOUND THEN
        RETURN false;
    END IF;
    SELECT * INTO b FROM wallet.last_balance WHERE wallet_id = p_wallet FOR UPDATE;
    IF at < b.as_of THEN
        RETURN false;
    END IF;
    UPDATE wallet.last_balance SET booked = p_booked, available = p_available, as_of = at,
            read_at = to_timestamp(p_now / 1000.0) WHERE wallet_id = p_wallet;
    RETURN b.booked <> p_booked OR b.available <> p_available;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON wallet.remote_wallet, wallet.movement_run, wallet.posting_step,
    wallet.remote_hold, wallet.last_balance FROM wallet_write;
REVOKE EXECUTE ON FUNCTION wallet.run_begin(uuid, text), wallet.run_end(uuid, text, text),
    wallet.step_record(uuid, integer, uuid, text, text),
    wallet.step_move(uuid, integer, text, bytea, text, bigint), wallet.step_park(uuid, integer),
    wallet.step_next(uuid), wallet.hold_ask(uuid, uuid, bigint, text, bigint),
    wallet.hold_answer(uuid, text, bytea, bigint), wallet.hold_move(uuid, text),
    wallet.tie_remote(uuid, text), wallet.note_balance(uuid, text, bigint, bigint, bigint, bigint)
    FROM PUBLIC;
GRANT EXECUTE ON FUNCTION wallet.run_begin(uuid, text), wallet.run_end(uuid, text, text),
    wallet.step_record(uuid, integer, uuid, text, text),
    wallet.step_move(uuid, integer, text, bytea, text, bigint), wallet.step_park(uuid, integer),
    wallet.step_next(uuid), wallet.hold_ask(uuid, uuid, bigint, text, bigint),
    wallet.hold_answer(uuid, text, bytea, bigint), wallet.hold_move(uuid, text),
    wallet.tie_remote(uuid, text), wallet.note_balance(uuid, text, bigint, bigint, bigint, bigint)
    TO wallet_write;
