-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Statements from outside, the movements that they prove, the matches between both and what does
-- not fit (settlement.md 2.5 to 2.7, 5.6 to 5.8).

-- Exceptions had only the kind `batch_differs`; the new table holds all kinds.
DROP TABLE settlement.exception;

CREATE FUNCTION settlement.refuse(code text) RETURNS void
LANGUAGE plpgsql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    RAISE EXCEPTION 'refused' USING ERRCODE = code;
END $$;

-- An ID of the platform: 128 bits that rise with the time, written in base 32.
CREATE FUNCTION settlement.new_id(prefix text) RETURNS text
LANGUAGE sql VOLATILE SET search_path = pg_catalog, pg_temp AS $$
    SELECT prefix || '_' || string_agg(substr('0123456789abcdefghjkmnpqrstvwxyz',
        substring(b.bits FROM p.at * 5 + 1 FOR 5)::bit(5)::integer + 1, 1), '' ORDER BY p.at)
    FROM (SELECT B'00' || ('x' || replace(uuidv7()::text, '-', ''))::bit(128) AS bits) AS b,
        generate_series(0, 25) AS p (at)
$$;

CREATE TABLE settlement.run (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id text NOT NULL UNIQUE DEFAULT settlement.new_id('rec'),
    source text NOT NULL CHECK (source ~ '^[A-Za-z0-9_.:-]{1,100}$'),
    business_date date NOT NULL,
    state text NOT NULL DEFAULT 'waiting' CHECK (state IN ('waiting', 'running', 'finished')),
    -- The last movement that was asked for, and the last step that is stored.
    cursor text,
    taken boolean NOT NULL DEFAULT false,
    step integer NOT NULL DEFAULT 0 CHECK (step BETWEEN 0 AND 9),
    sums jsonb NOT NULL DEFAULT '{}',
    UNIQUE (source, business_date)
);
SELECT kit.keep('settlement.run', 'state');
CREATE INDEX run_open ON settlement.run (business_date, row_id) WHERE state <> 'finished';

CREATE TABLE settlement.statement (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id uuid NOT NULL UNIQUE DEFAULT uuidv7(),
    source text NOT NULL CHECK (source ~ '^[A-Za-z0-9_.:-]{1,100}$'),
    account_id text NOT NULL CHECK (account_id ~ '^lac_[0-9a-z]{26}$'),
    kind text NOT NULL CHECK (kind IN ('account_statement', 'settlement_report', 'card_clearing',
        'provider_entries')),
    number text NOT NULL CHECK (number ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    version integer NOT NULL CHECK (version BETWEEN 1 AND 1000),
    -- The number of the one before, where the outside system counts.
    before_number text,
    business_date date NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    opening bigint NOT NULL,
    closing bigint NOT NULL,
    total_debit bigint NOT NULL CHECK (total_debit >= 0),
    total_credit bigint NOT NULL CHECK (total_credit >= 0),
    line_count integer NOT NULL CHECK (line_count >= 0),
    covers_from timestamptz NOT NULL,
    covers_to timestamptz NOT NULL,
    calculated text[] NOT NULL DEFAULT '{}',
    origin text NOT NULL CHECK (origin IN ('file', 'call', 'hand')),
    raw_hash bytea NOT NULL CHECK (octet_length(raw_hash) = 32),
    first_signer text,
    second_signer text,
    watched boolean NOT NULL,
    complete boolean NOT NULL DEFAULT false,
    follows boolean NOT NULL DEFAULT false,
    state text NOT NULL DEFAULT 'received' CHECK (state IN ('received', 'compared', 'replaced')),
    UNIQUE (source, account_id, kind, number, version),
    CHECK (covers_from < covers_to),
    CHECK (opening + total_credit - total_debit = closing),
    -- By hand and as a correction only with two people (STL-051, STL-054).
    CHECK ((first_signer IS NULL) = (second_signer IS NULL) AND first_signer <> second_signer),
    CHECK (origin <> 'hand' AND version = 1 OR first_signer IS NOT NULL),
    CHECK (complete OR NOT follows AND state <> 'compared')
);
SELECT kit.keep('settlement.statement', 'state');
CREATE INDEX statement_day ON settlement.statement (source, business_date, row_id);
CREATE INDEX statement_chain ON settlement.statement (source, account_id, kind, covers_to)
    WHERE complete AND state <> 'replaced';
CREATE INDEX statement_account ON settlement.statement (account_id, business_date, row_id);

CREATE FUNCTION settlement.guard_statement() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state = 'replaced' OR OLD.complete AND NOT NEW.complete
        OR OLD.state = 'compared' AND NEW.state = 'received'
        OR to_jsonb(OLD) - '{cause_id,complete,follows,state}'::text[]
            <> to_jsonb(NEW) - '{cause_id,complete,follows,state}'::text[] THEN
        RAISE EXCEPTION 'a statement does not change' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard BEFORE UPDATE ON settlement.statement
    FOR EACH ROW EXECUTE FUNCTION settlement.guard_statement();

CREATE TABLE settlement.match (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id uuid NOT NULL UNIQUE DEFAULT uuidv7(),
    run_row bigint REFERENCES settlement.run,
    rule text NOT NULL CHECK (rule IN ('1', '2', '3', '4', '5', '6', 'hand')),
    -- What the line has more than the movements, in the currency of the statement.
    difference bigint NOT NULL DEFAULT 0,
    first_signer text,
    second_signer text,
    ended_at timestamptz,
    CHECK ((rule = 'hand') = (first_signer IS NOT NULL) AND first_signer <> second_signer
        AND (first_signer IS NULL) = (second_signer IS NULL))
);
SELECT kit.keep('settlement.match', 'state');

CREATE FUNCTION settlement.guard_match() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.ended_at IS NOT NULL OR NEW.ended_at IS NULL
        OR to_jsonb(OLD) - '{cause_id,ended_at}'::text[]
            <> to_jsonb(NEW) - '{cause_id,ended_at}'::text[] THEN
        RAISE EXCEPTION 'a match only ends' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard BEFORE UPDATE ON settlement.match
    FOR EACH ROW EXECUTE FUNCTION settlement.guard_match();

CREATE TABLE settlement.statement_line (
    cause_id uuid NOT NULL,
    statement_row bigint NOT NULL REFERENCES settlement.statement,
    position integer NOT NULL CHECK (position >= 1),
    external_ref text NOT NULL CHECK (external_ref ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    request_key text CHECK (request_key ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    movement_reference text CHECK (movement_reference ~ '^[A-Za-z0-9-]{1,100}$'),
    structured_reference text CHECK (structured_reference ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    side text NOT NULL CHECK (side IN ('debit', 'credit')),
    amount bigint NOT NULL CHECK (amount > 0),
    fee bigint CHECK (fee >= 0),
    -- The amount in the currency of the movement, where the line names one.
    named_currency text CHECK (named_currency ~ '^[A-Z]{3}$'),
    named_amount bigint CHECK (named_amount > 0),
    booked_at timestamptz NOT NULL,
    value_date date NOT NULL,
    entry_code text CHECK (entry_code ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    reverses_entry_ref text CHECK (reverses_entry_ref ~ '^[A-Za-z0-9_.:/-]{1,100}$'),
    result text NOT NULL DEFAULT 'open'
        CHECK (result IN ('open', 'matched', 'cancelled_out', 'exception')),
    match_row bigint REFERENCES settlement.match,
    -- The place of the same line in the version before.
    was integer,
    PRIMARY KEY (statement_row, position),
    CHECK ((named_currency IS NULL) = (named_amount IS NULL)),
    CHECK ((result = 'matched') = (match_row IS NOT NULL))
);
SELECT kit.keep('settlement.statement_line', 'state');
CREATE INDEX line_open ON settlement.statement_line (statement_row, position) WHERE result = 'open';
CREATE INDEX line_match ON settlement.statement_line (match_row) WHERE match_row IS NOT NULL;
CREATE UNIQUE INDEX line_was ON settlement.statement_line (statement_row, was) WHERE was IS NOT NULL;
CREATE INDEX line_ref ON settlement.statement_line (statement_row, external_ref);

CREATE FUNCTION settlement.guard_statement_line() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF to_jsonb(OLD) - '{cause_id,result,match_row,was}'::text[]
        <> to_jsonb(NEW) - '{cause_id,result,match_row,was}'::text[] THEN
        RAISE EXCEPTION 'a line does not change' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard BEFORE UPDATE ON settlement.statement_line
    FOR EACH ROW EXECUTE FUNCTION settlement.guard_statement_line();

-- A movement that leaves or enters the system, as `movement` and the ledger tell it.
CREATE TABLE settlement.crossing (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    source text NOT NULL CHECK (source ~ '^[A-Za-z0-9_.:-]{1,100}$'),
    movement_id text NOT NULL CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    side text NOT NULL CHECK (side IN ('debit', 'credit')),
    account_id text,
    counterparty text,
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    -- What the ledger expects in the statement, which can have another currency.
    expected bigint NOT NULL CHECK (expected > 0),
    expected_currency text NOT NULL CHECK (expected_currency ~ '^[A-Z]{3}$'),
    reference text,
    request_key text,
    external_ref text,
    structured_reference text,
    -- The file, report or clearing of which the outside system shows only the sum.
    part_of text,
    business_date date NOT NULL,
    sent_at timestamptz NOT NULL,
    -- After it the payment can no longer be executed.
    ends_at timestamptz NOT NULL,
    state text NOT NULL CHECK (state IN ('unknown', 'completed', 'failed')),
    customer_paid boolean NOT NULL,
    result text NOT NULL DEFAULT 'open'
        CHECK (result IN ('open', 'matched', 'cancelled_out', 'exception')),
    match_row bigint REFERENCES settlement.match,
    UNIQUE (source, movement_id, side),
    CHECK (currency <> expected_currency OR amount = expected),
    CHECK ((result = 'matched') = (match_row IS NOT NULL))
);
SELECT kit.keep('settlement.crossing', 'state');
CREATE INDEX crossing_open ON settlement.crossing (source, ends_at) WHERE result = 'open';
CREATE INDEX crossing_key ON settlement.crossing (source, request_key) WHERE request_key IS NOT NULL;
CREATE INDEX crossing_reference ON settlement.crossing (source, reference) WHERE reference IS NOT NULL;
CREATE INDEX crossing_ref ON settlement.crossing (source, external_ref) WHERE external_ref IS NOT NULL;
CREATE INDEX crossing_part ON settlement.crossing (source, part_of) WHERE part_of IS NOT NULL;
CREATE INDEX crossing_match ON settlement.crossing (match_row) WHERE match_row IS NOT NULL;

CREATE FUNCTION settlement.guard_crossing() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    -- A final state stays (MOV-026); only an unknown one becomes known.
    IF OLD.state <> 'unknown' AND NEW.state <> OLD.state
        OR to_jsonb(OLD) - '{cause_id,state,result,match_row,external_ref}'::text[]
            <> to_jsonb(NEW) - '{cause_id,state,result,match_row,external_ref}'::text[] THEN
        RAISE EXCEPTION 'a movement does not change' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard BEFORE UPDATE ON settlement.crossing
    FOR EACH ROW EXECUTE FUNCTION settlement.guard_crossing();

CREATE TABLE settlement.exception (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id text NOT NULL UNIQUE DEFAULT settlement.new_id('exc'),
    kind text NOT NULL CHECK (kind IN ('missing_outside', 'missing_inside', 'unknown_credit',
        'amount_differs', 'contradicts_final', 'executed_twice', 'currency_differs', 'date_differs',
        'balance_break', 'statement_missing', 'statement_changed', 'batch_differs', 'mirror_differs',
        'transit_differs')),
    source text NOT NULL,
    business_date date NOT NULL,
    amount bigint NOT NULL CHECK (amount >= 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    account_id text,
    movement_id text,
    crossing_row bigint REFERENCES settlement.crossing,
    statement_row bigint REFERENCES settlement.statement,
    position integer,
    batch_id text REFERENCES settlement.batch,
    counterparty text,
    customer_charged boolean NOT NULL DEFAULT false,
    opened_at timestamptz NOT NULL,
    due_at timestamptz NOT NULL CHECK (due_at > opened_at),
    state text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'proposed', 'resolved')),
    resolution text,
    resolved_by text[] NOT NULL DEFAULT '{}',
    evidence text[] NOT NULL DEFAULT '{}',
    first_signer text,
    second_signer text,
    -- What it is about: the same difference is never open twice (STL-080).
    subject text NOT NULL,
    CHECK ((statement_row IS NULL) = (position IS NULL) OR kind IN ('balance_break')),
    CHECK ((state = 'resolved') <= (resolution IS NOT NULL)),
    CHECK ((first_signer IS NULL) = (second_signer IS NULL) AND first_signer <> second_signer),
    CHECK (state <> 'proposed' OR first_signer IS NOT NULL AND cardinality(evidence) > 0)
);
SELECT kit.keep('settlement.exception', 'state');
CREATE UNIQUE INDEX exception_subject ON settlement.exception (subject) WHERE state <> 'resolved';
CREATE INDEX exception_open ON settlement.exception (due_at, row_id) WHERE state <> 'resolved';
CREATE INDEX exception_movement ON settlement.exception (movement_id, row_id);
CREATE INDEX exception_party ON settlement.exception (counterparty, row_id);
CREATE INDEX exception_account ON settlement.exception (account_id)
    WHERE state <> 'resolved' AND kind = 'missing_inside';
CREATE INDEX exception_day ON settlement.exception (source, business_date);
CREATE INDEX exception_line ON settlement.exception (statement_row, position);

CREATE FUNCTION settlement.guard_exception() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.state = 'resolved' OR to_jsonb(OLD)
            - '{cause_id,state,resolution,resolved_by,evidence,first_signer,second_signer,
                statement_row,position,subject}'::text[]
        <> to_jsonb(NEW) - '{cause_id,state,resolution,resolved_by,evidence,first_signer,
                second_signer,statement_row,position,subject}'::text[] THEN
        RAISE EXCEPTION 'an exception that is resolved is final' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard BEFORE UPDATE ON settlement.exception
    FOR EACH ROW EXECUTE FUNCTION settlement.guard_exception();

-- What the module tells other modules, each once under its name.
CREATE TABLE settlement.errand (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    task text NOT NULL CHECK (task ~ '^[a-z_]{1,40}$'),
    name text NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    what jsonb NOT NULL,
    next_at timestamptz NOT NULL,
    tries integer NOT NULL DEFAULT 0,
    done boolean NOT NULL DEFAULT false,
    UNIQUE (task, name)
);
SELECT kit.keep('settlement.errand', 'state');
CREATE INDEX errand_due ON settlement.errand (next_at, row_id) WHERE NOT done;

CREATE FUNCTION settlement.send(task text, name text, what jsonb, at timestamptz) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO settlement.errand (task, name, what, next_at) VALUES (task, name, what, at)
    ON CONFLICT DO NOTHING
$$;
