-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The gate of one external system. The role reads, and changes only through these functions:
-- a permit counts once, the minute is counted, stop orders hold, and nothing is taken back.

DO $$
BEGIN
    IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'wallet_gate') THEN
        CREATE ROLE wallet_gate LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
    END IF;
END
$$;
ALTER ROLE wallet_gate SET lock_timeout = '2s';
ALTER ROLE wallet_gate SET statement_timeout = '3s';
ALTER ROLE wallet_gate SET idle_in_transaction_session_timeout = '5s';

CREATE SCHEMA gate;

-- The one row that orders requests against stop orders and registrations.
CREATE TABLE gate.head (
    one     boolean PRIMARY KEY DEFAULT true CHECK (one),
    version bigint NOT NULL DEFAULT 0,
    digest  bytea
);
INSERT INTO gate.head DEFAULT VALUES;

CREATE TABLE gate.lane (operation text PRIMARY KEY);

-- One row for each request that was let through, for the number of the minute.
CREATE TABLE gate.sent (
    n         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    operation text NOT NULL,
    at        bigint NOT NULL,
    lines     bigint NOT NULL CHECK (lines > 0)
);
CREATE INDEX sent_minute ON gate.sent (operation, at);

-- One row for each permit. `sending` that stays is an outcome that nobody knows.
CREATE TABLE gate.used (
    permit      text PRIMARY KEY,
    permit_hash bytea NOT NULL UNIQUE CHECK (octet_length(permit_hash) = 32),
    instruction bytea NOT NULL UNIQUE CHECK (octet_length(instruction) = 32),
    request_key text NOT NULL UNIQUE,
    operation   text NOT NULL,
    amount      bigint NOT NULL CHECK (amount > 0),
    currency    text NOT NULL,
    at          bigint NOT NULL,
    state       text NOT NULL DEFAULT 'sending'
        CHECK (state IN ('sending', 'answered', 'no_answer', 'unsent'))
);
CREATE INDEX used_minute ON gate.used (operation, currency, at);

CREATE TABLE gate.stop (
    n         bigint PRIMARY KEY CHECK (n > 0),
    statement text NOT NULL,
    scope     text NOT NULL,
    holds     boolean NOT NULL,
    -- The gate cannot tell what such a scope covers: it holds the permits made before.
    before    boolean NOT NULL,
    until     bigint,
    made      bigint NOT NULL
);
CREATE INDEX stop_scope ON gate.stop (scope) WHERE holds;
CREATE INDEX stop_before ON gate.stop (made) WHERE holds AND before;

-- What went out and came in, sealed for the watch, or of a message without money its size and
-- hash only.
CREATE TABLE gate.record (
    n            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    operation    text NOT NULL,
    at           bigint NOT NULL,
    statements   text[] NOT NULL,
    request      bytea,
    request_size bigint NOT NULL,
    request_hash bytea NOT NULL,
    answer       bytea,
    answer_size  bigint,
    answer_hash  bytea
);

CREATE TABLE gate.alarm (
    n      bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    reason text NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 100),
    at     bigint NOT NULL
);

-- A later version, or the same with the same content.
CREATE FUNCTION gate.register(number bigint, content bytea) RETURNS boolean
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    UPDATE gate.head SET version = number, digest = content
        WHERE number > version OR (number = version AND content = digest);
    RETURN FOUND;
END
$$;

-- Whether a stop order holds one of these scopes. A missing number holds everything.
CREATE FUNCTION gate.held(scopes text[], at_time bigint, made_at bigint) RETURNS boolean
    LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog
AS $$
    SELECT (SELECT count(*) <> coalesce(max(n), 0) FROM gate.stop)
        OR EXISTS (SELECT FROM gate.stop s WHERE s.holds
            AND (s.until IS NULL OR s.until > at_time)
            AND (s.scope = ANY(scopes) OR (s.before AND made_at <= s.made)))
$$;

-- Lets one request through: all of its permits or none. The head is shared, so that no stop
-- order and no registration comes between; the lane is held, so that the minute is counted right.
CREATE FUNCTION gate.take(number bigint, op text, at_time bigint, made_at bigint,
    most_count bigint, most_amount bigint, scopes text[], permits text[], hashes bytea[],
    instructions bytea[], keys text[], amounts bigint[], currencies text[]) RETURNS text
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
DECLARE taken bigint := greatest(cardinality(permits), 1);
BEGIN
    PERFORM 1 FROM gate.head WHERE version = number FOR SHARE;
    IF NOT FOUND THEN RETURN 'old'; END IF;
    INSERT INTO gate.lane VALUES (op) ON CONFLICT DO NOTHING;
    PERFORM 1 FROM gate.lane WHERE operation = op FOR UPDATE;
    IF EXISTS (SELECT FROM gate.used u WHERE u.permit = ANY(permits)
            OR u.permit_hash = ANY(hashes) OR u.instruction = ANY(instructions)
            OR u.request_key = ANY(keys)) THEN
        IF EXISTS (SELECT FROM gate.used u WHERE u.state = 'sending'
                AND (u.permit = ANY(permits) OR u.instruction = ANY(instructions))) THEN
            RETURN 'unknown';
        END IF;
        RETURN 'used';
    END IF;
    IF gate.held(scopes, at_time, made_at) THEN RETURN 'stopped'; END IF;
    IF (SELECT coalesce(sum(s.lines), 0) FROM gate.sent s
            WHERE s.operation = op AND s.at > at_time - 60000) + taken > most_count THEN
        RETURN 'rate';
    END IF;
    IF EXISTS (SELECT FROM unnest(amounts, currencies) AS n(amount, currency)
            GROUP BY n.currency
            HAVING sum(n.amount) + (SELECT coalesce(sum(u.amount), 0) FROM gate.used u
                WHERE u.operation = op AND u.currency = n.currency AND u.at > at_time - 60000
                    AND u.state <> 'unsent') > most_amount) THEN
        RETURN 'rate';
    END IF;
    BEGIN
        INSERT INTO gate.used (permit, permit_hash, instruction, request_key, operation, amount,
                currency, at)
            SELECT p, h, i, k, op, a, c, at_time
            FROM unnest(permits, hashes, instructions, keys, amounts, currencies)
                AS n(p, h, i, k, a, c);
    EXCEPTION WHEN unique_violation THEN
        RETURN 'used';
    END;
    INSERT INTO gate.sent (operation, at, lines) VALUES (op, at_time, taken);
    RETURN 'ok';
END
$$;

CREATE FUNCTION gate.finish(permits text[], now_is text) RETURNS void
    LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog
AS $$ UPDATE gate.used SET state = now_is WHERE permit = ANY(permits) AND state = 'sending' $$;

CREATE FUNCTION gate.keep(op text, at_time bigint, signed text[], sent bytea, sent_size bigint,
    sent_hash bytea, got bytea, got_size bigint, got_hash bytea) RETURNS void
    LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog
AS $$
    INSERT INTO gate.record (operation, at, statements, request, request_size, request_hash,
            answer, answer_size, answer_hash)
        VALUES (op, at_time, signed, sent, sent_size, sent_hash, got, got_size, got_hash)
$$;

-- False if another statement has this number.
CREATE FUNCTION gate.put_stop(number bigint, signed text, what text, holding boolean,
    earlier boolean, ends bigint, made_at bigint) RETURNS boolean
    LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog
AS $$
BEGIN
    PERFORM 1 FROM gate.head FOR UPDATE;
    INSERT INTO gate.stop VALUES (number, signed, what, holding, earlier, ends, made_at)
        ON CONFLICT (n) DO NOTHING;
    RETURN EXISTS (SELECT FROM gate.stop WHERE n = number AND statement = signed);
END
$$;

CREATE FUNCTION gate.raise_alarm(why text, at_time bigint) RETURNS void
    LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog
AS $$ INSERT INTO gate.alarm (reason, at) VALUES (why, at_time) $$;

REVOKE ALL ON ALL FUNCTIONS IN SCHEMA gate FROM PUBLIC;
GRANT USAGE ON SCHEMA gate TO wallet_gate;
GRANT SELECT ON ALL TABLES IN SCHEMA gate TO wallet_gate;
GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA gate TO wallet_gate;
