-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- Cash from a machine with a code (CRD-080 to CRD-086).

CREATE TABLE cards.cash_order (
    id uuid PRIMARY KEY,
    party_id text NOT NULL CHECK (party_id ~ '^pty_'),
    wallet text NOT NULL CHECK (wallet ~ '^wal_'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    amount_minor bigint NOT NULL CHECK (amount_minor > 0),
    total_minor bigint NOT NULL CHECK (total_minor >= amount_minor),
    quote_id text NOT NULL UNIQUE CHECK (quote_id ~ '^qte_'),
    movement_id text UNIQUE CHECK (movement_id ~ '^mov_'),
    -- What is typed at the machine. The code itself is kept nowhere.
    number text CHECK (number ~ '^[0-9]{9}$'),
    code_hash text CHECK (code_hash ~ '^[0-9a-f]{64}$'),
    ends_ms bigint NOT NULL,
    created_ms bigint NOT NULL CHECK (created_ms < ends_ms),
    asked_ms bigint,
    state text NOT NULL CHECK (state IN ('quoted', 'ready', 'asked', 'given', 'not_given',
        'cancelled', 'expired', 'locked')),
    given_minor bigint CHECK (given_minor BETWEEN 1 AND amount_minor),
    -- Whether `movement` has to hear the end, or has heard it.
    money text NOT NULL CHECK (money IN ('open', 'due', 'done')),
    -- When the job looks at the order again.
    next_ms bigint NOT NULL,
    cause_id uuid NOT NULL,
    CHECK ((number IS NULL) = (code_hash IS NULL) AND (number IS NULL) = (movement_id IS NULL)),
    CHECK (state NOT IN ('ready', 'asked', 'given', 'not_given', 'locked')
        OR number IS NOT NULL),
    CHECK ((state IN ('asked', 'given', 'not_given')) = (asked_ms IS NOT NULL)),
    CHECK ((state = 'given') = (given_minor IS NOT NULL)),
    CHECK ((state IN ('quoted', 'ready', 'asked')) = (money = 'open'))
);
SELECT kit.keep('cards.cash_order', 'state');
CREATE INDEX cash_party ON cards.cash_order (party_id, created_ms DESC);
-- One order of a person at a time, and no two open orders with one number.
CREATE UNIQUE INDEX cash_open ON cards.cash_order (party_id)
    WHERE state IN ('quoted', 'ready', 'asked');
CREATE UNIQUE INDEX cash_number ON cards.cash_order (number) WHERE state IN ('ready', 'asked');
CREATE INDEX cash_due ON cards.cash_order (next_ms) WHERE money <> 'done';

-- What was ordered never changes, a state only goes on, and the money is settled once.
CREATE FUNCTION cards.guard_cash() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_next text[];
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'quoted' THEN
            RAISE EXCEPTION 'an order of cash begins quoted' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.party_id, NEW.wallet, NEW.currency, NEW.amount_minor, NEW.total_minor,
        NEW.quote_id, NEW.ends_ms, NEW.created_ms) IS DISTINCT FROM (OLD.id, OLD.party_id,
        OLD.wallet, OLD.currency, OLD.amount_minor, OLD.total_minor, OLD.quote_id, OLD.ends_ms,
        OLD.created_ms)
        OR (OLD.number IS NOT NULL AND (NEW.number, NEW.code_hash, NEW.movement_id)
            IS DISTINCT FROM (OLD.number, OLD.code_hash, OLD.movement_id))
        OR (OLD.asked_ms IS NOT NULL AND NEW.asked_ms IS DISTINCT FROM OLD.asked_ms) THEN
        RAISE EXCEPTION 'an order of cash does not change' USING ERRCODE = 'WC003';
    END IF;
    v_next := CASE OLD.state
        WHEN 'quoted' THEN ARRAY['ready', 'cancelled', 'expired']
        WHEN 'ready' THEN ARRAY['asked', 'cancelled', 'expired', 'locked']
        WHEN 'asked' THEN ARRAY['given', 'not_given']
        ELSE ARRAY[]::text[] END;
    IF NEW.state <> OLD.state AND NOT NEW.state = ANY (v_next) THEN
        RAISE EXCEPTION 'an order of cash does not go back' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.money = 'done' AND NEW.money <> 'done' THEN
        RAISE EXCEPTION 'the money of an order is settled once' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_cash BEFORE INSERT OR UPDATE ON cards.cash_order
    FOR EACH ROW EXECUTE FUNCTION cards.guard_cash();
ALTER TABLE cards.cash_order ENABLE ALWAYS TRIGGER guard_cash;

-- A question of the processor and its answer, kept before the answer leaves.
CREATE TABLE cards.cash_question (
    connector text NOT NULL,
    request_ref text NOT NULL CHECK (char_length(request_ref) BETWEEN 1 AND 64),
    -- A keyed hash, because the question holds the code.
    content text NOT NULL CHECK (content ~ '^[0-9a-f]{64}$'),
    -- The order, only where the answer was yes.
    order_id uuid UNIQUE REFERENCES cards.cash_order (id),
    asked_ms bigint NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (connector, request_ref)
);
SELECT kit.keep('cards.cash_question', 'history');

-- A yes is given once, and only to an order that this transaction has moved to `asked`.
CREATE FUNCTION cards.guard_cash_question() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.order_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM cards.cash_order AS o
        WHERE o.id = NEW.order_id AND o.state = 'asked' AND o.asked_ms = NEW.asked_ms) THEN
        RAISE EXCEPTION 'this order gives no cash' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_cash_question BEFORE INSERT ON cards.cash_question
    FOR EACH ROW EXECUTE FUNCTION cards.guard_cash_question();
ALTER TABLE cards.cash_question ENABLE ALWAYS TRIGGER guard_cash_question;

-- Wrong questions of a machine and wrong codes of a person within a window.
CREATE TABLE cards.cash_tries (
    kind text NOT NULL CHECK (kind IN ('machine', 'person')),
    who text NOT NULL CHECK (char_length(who) BETWEEN 1 AND 200),
    began_ms bigint NOT NULL,
    wrong integer NOT NULL CHECK (wrong >= 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (kind, who)
);
SELECT kit.keep('cards.cash_tries', 'state');
