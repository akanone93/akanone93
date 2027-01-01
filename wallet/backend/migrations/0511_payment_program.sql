-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Programs that pay for a person (PMT-100 to PMT-106). This module moves no money: each payment
-- rests on the mandate of movement, which counts amount, sum, shops and orders itself, or on the
-- approval of the person. What the person sees and decides stands here.

CREATE TABLE payment.program (
    cause_id uuid NOT NULL,
    mandate_id text PRIMARY KEY CHECK (mandate_id ~ '^mnd_[0-9a-z]{26}$'),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    name text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 60),
    public_key bytea NOT NULL CHECK (octet_length(public_key) = 65),
    source_kind text NOT NULL CHECK (source_kind IN ('wallet', 'account')),
    source_id text NOT NULL CHECK (source_id ~ '^[0-9a-z_-]{1,64}$'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    most bigint NOT NULL CHECK (most > 0),
    period text NOT NULL CHECK (period IN ('daily', 'weekly', 'monthly')),
    period_most bigint NOT NULL CHECK (period_most >= most),
    ask_above bigint CHECK (ask_above BETWEEN 1 AND most),
    merchants text[] NOT NULL CHECK (cardinality(merchants) BETWEEN 1 AND 20
        AND array_position(merchants, NULL) IS NULL),
    last_day date NOT NULL,
    approval_id text NOT NULL,
    -- How many payments have got a number of the mandate.
    executions integer NOT NULL DEFAULT 0 CHECK (executions >= 0),
    state text NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'ended')),
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
SELECT kit.keep('payment.program', 'state');
CREATE INDEX program_party ON payment.program (party_id, created_at);

CREATE TABLE payment.program_payment (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    mandate_id text NOT NULL REFERENCES payment.program (mandate_id),
    -- The number that the program has given and signed: one number is one payment.
    order_id uuid NOT NULL,
    merchant_id text NOT NULL CHECK (merchant_id ~ '^mer_[0-9a-z]{26}$'),
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    until timestamptz NOT NULL,
    signature text NOT NULL CHECK (signature ~ '^[A-Za-z0-9+/]{86}==$'),
    -- The number under the mandate; none for a payment on which the person decides.
    execution integer CHECK (execution > 0),
    answer_until timestamptz,
    state text NOT NULL CHECK (state IN ('waiting', 'accepted', 'sending', 'paid', 'refused')),
    quote_id text CHECK (quote_id ~ '^qte_[0-9a-z]{26}$'),
    reason text CHECK (reason ~ '^[a-z0-9_]{1,64}$'),
    looked_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    UNIQUE (mandate_id, order_id),
    UNIQUE (mandate_id, execution),
    CHECK ((execution IS NULL) = (answer_until IS NOT NULL)),
    CHECK (state NOT IN ('waiting', 'accepted') OR execution IS NULL),
    CHECK (state <> 'sending' OR execution IS NOT NULL),
    CHECK (state NOT IN ('accepted', 'paid') OR quote_id IS NOT NULL),
    CHECK ((state = 'refused') = (reason IS NOT NULL))
);
SELECT kit.keep('payment.program_payment', 'state');
-- One open question for each program: it cannot flood the person with them.
CREATE UNIQUE INDEX program_payment_question ON payment.program_payment (mandate_id)
    WHERE state IN ('waiting', 'accepted');
CREATE INDEX program_payment_list ON payment.program_payment (mandate_id, created_at, id);
CREATE INDEX program_payment_open ON payment.program_payment (looked_at NULLS FIRST)
    WHERE state IN ('waiting', 'accepted', 'sending');

-- What was decided stays so, and the facts of a payment never change.
CREATE FUNCTION payment.guard_program_payment() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $body$
BEGIN
    IF OLD.state IN ('paid', 'refused')
        OR (NEW.id, NEW.mandate_id, NEW.order_id, NEW.merchant_id, NEW.amount, NEW.currency)
            IS DISTINCT FROM
            (OLD.id, OLD.mandate_id, OLD.order_id, OLD.merchant_id, OLD.amount, OLD.currency)
        OR (NEW.until, NEW.signature, NEW.execution, NEW.answer_until)
            IS DISTINCT FROM (OLD.until, OLD.signature, OLD.execution, OLD.answer_until)
        OR (OLD.quote_id IS NOT NULL AND NEW.quote_id IS DISTINCT FROM OLD.quote_id)
        OR (NEW.state = 'waiting' AND OLD.state <> 'waiting') THEN
        RAISE EXCEPTION 'a payment of a program does not change like this'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END
$body$;
CREATE TRIGGER guard_program_payment BEFORE UPDATE ON payment.program_payment
    FOR EACH ROW EXECUTE FUNCTION payment.guard_program_payment();

-- An ended program stays ended and its bounds never change: another bound is another mandate.
CREATE FUNCTION payment.guard_program() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $body$
BEGIN
    IF OLD.state = 'ended' OR NEW.executions < OLD.executions
        OR to_jsonb(NEW) - 'state' - 'executions' - 'cause_id'
            IS DISTINCT FROM to_jsonb(OLD) - 'state' - 'executions' - 'cause_id' THEN
        RAISE EXCEPTION 'a program does not change like this' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END
$body$;
CREATE TRIGGER guard_program BEFORE UPDATE ON payment.program
    FOR EACH ROW EXECUTE FUNCTION payment.guard_program();

-- The program, locked until the end of the transaction, if it may pay this; whether the person
-- decides. Two orders of one program stand in a row here.
CREATE FUNCTION payment.lock_program(of_mandate text, today date, shop text, money text,
    units bigint) RETURNS TABLE (party_id text, asks boolean)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $body$
DECLARE
    held payment.program;
BEGIN
    SELECT * INTO held FROM payment.program AS p WHERE p.mandate_id = of_mandate FOR UPDATE;
    IF held.state = 'active' AND held.last_day >= today AND shop = ANY (held.merchants)
        AND money = held.currency AND units BETWEEN 1 AND held.most
        AND NOT payment.party_stopped(held.party_id) THEN
        RETURN QUERY SELECT held.party_id, coalesce(units > held.ask_above, false);
    END IF;
END
$body$;
REVOKE ALL ON FUNCTION payment.lock_program(text, date, text, text, bigint) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION payment.lock_program(text, date, text, text, bigint) TO payment_write;
