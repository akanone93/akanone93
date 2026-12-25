-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Schema and roles. Each table that follows is registered with kit.keep, which
-- gives the rights of the roles; rules that protect money are constraints here.

SELECT kit.add_module('settlement');
SELECT kit.add_part('settlement', '{settlement}', '{}');

-- One row for each counterparty and currency: exactly one agreement, one ledger account, and
-- the row that every change of its batches locks first.
CREATE TABLE settlement.counterparty (
    cause_id uuid NOT NULL,
    counterparty text NOT NULL CHECK (counterparty ~ '^[A-Za-z0-9_]{1,64}$'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    agreement_id text NOT NULL UNIQUE,
    party_id text NOT NULL,
    account_id text NOT NULL UNIQUE,
    suspended boolean NOT NULL DEFAULT false,
    ended_at timestamptz,
    PRIMARY KEY (counterparty, currency)
);
SELECT kit.keep('settlement.counterparty', 'state');

CREATE TABLE settlement.agreement (
    cause_id uuid NOT NULL,
    agreement_id text NOT NULL REFERENCES settlement.counterparty (agreement_id),
    version integer NOT NULL CHECK (version > 0),
    profile text NOT NULL CHECK (profile ~ '^[A-Za-z0-9_]{1,64}$'),
    schedule text NOT NULL CHECK (schedule ~ '^[A-Za-z0-9_]{1,64}$'),
    delay_days integer NOT NULL CHECK (delay_days BETWEEN 0 AND 30),
    minimum bigint NOT NULL CHECK (minimum >= 0),
    reserve_share integer NOT NULL CHECK (reserve_share BETWEEN 0 AND 1000000),
    reserve_days integer NOT NULL CHECK (reserve_days BETWEEN 0 AND 365),
    reserve_max bigint NOT NULL CHECK (reserve_max >= 0),
    pay_to text NOT NULL CHECK (pay_to IN ('wallet', 'account')),
    destination_id text CHECK (destination_id ~ '^[A-Za-z0-9_.-]{1,64}$'),
    instant boolean NOT NULL,
    -- The float of an agent that stays; only what is above it is paid, to an account.
    float_ceiling bigint CHECK (float_ceiling >= 0),
    CHECK (float_ceiling IS NULL OR pay_to = 'account'),
    valid_from timestamptz NOT NULL,
    PRIMARY KEY (agreement_id, version),
    CHECK (pay_to <> 'wallet' OR destination_id IS NOT NULL)
);
SELECT kit.keep('settlement.agreement', 'history');

CREATE FUNCTION settlement.guard_agreement() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    last settlement.agreement;
BEGIN
    PERFORM 1 FROM settlement.counterparty c WHERE c.agreement_id = NEW.agreement_id FOR UPDATE;
    SELECT a.* INTO last FROM settlement.agreement a WHERE a.agreement_id = NEW.agreement_id
    ORDER BY a.version DESC LIMIT 1;
    IF NEW.version <> coalesce(last.version, 0) + 1 OR NEW.valid_from <= last.valid_from THEN
        RAISE EXCEPTION 'versions follow each other in number and time' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON settlement.agreement
    FOR EACH ROW EXECUTE FUNCTION settlement.guard_agreement();

CREATE TABLE settlement.batch (
    cause_id uuid NOT NULL,
    id text PRIMARY KEY CHECK (id ~ '^stb_[0-9a-z]{26}$'),
    number integer NOT NULL,
    counterparty text NOT NULL,
    currency text NOT NULL,
    agreement_id text NOT NULL,
    agreement_version integer NOT NULL,
    party_id text NOT NULL,
    account_id text NOT NULL,
    kind text CHECK (kind IN ('regular', 'instant', 'closing')),
    seq_from bigint NOT NULL,
    seq_to bigint NOT NULL,
    cut_at timestamptz,
    -- With the timing `delayed`: every line of the batch was posted before this.
    delay_bound timestamptz,
    business_date date,
    gross bigint NOT NULL DEFAULT 0,
    fees bigint NOT NULL DEFAULT 0,
    taxes bigint NOT NULL DEFAULT 0,
    refunds bigint NOT NULL DEFAULT 0,
    chargebacks bigint NOT NULL DEFAULT 0,
    corrections bigint NOT NULL DEFAULT 0,
    carried_in bigint NOT NULL DEFAULT 0,
    reserve_released bigint NOT NULL DEFAULT 0 CHECK (reserve_released >= 0),
    debt_recovered bigint NOT NULL DEFAULT 0 CHECK (debt_recovered >= 0),
    reserve_kept bigint NOT NULL DEFAULT 0 CHECK (reserve_kept >= 0),
    charge bigint NOT NULL DEFAULT 0 CHECK (charge >= 0),
    payout bigint NOT NULL DEFAULT 0 CHECK (payout >= 0),
    carried_out bigint NOT NULL DEFAULT 0,
    -- The float that stays up to the ceiling: the batch after this one carries it in.
    float_kept bigint NOT NULL DEFAULT 0 CHECK (float_kept >= 0),
    line_count integer NOT NULL DEFAULT 0,
    lines_hash bytea CHECK (octet_length(lines_hash) = 32),
    warnings text[] NOT NULL DEFAULT '{}',
    money_step bigint,
    differs boolean NOT NULL DEFAULT false,
    movements text[] NOT NULL DEFAULT '{}',
    prepared_by text,
    -- Where a payout at once was confirmed to go.
    pay_to text CHECK (pay_to IN ('wallet', 'account')),
    destination_id text,
    -- The batch that has taken over the amount of this carried one.
    carried_into text REFERENCES settlement.batch,
    request_key text UNIQUE,
    request_content text,
    state text NOT NULL CHECK (state IN
        ('open', 'closed', 'approved', 'held', 'carried', 'paying', 'paid', 'failed')),
    decided_by text CHECK (decided_by IN ('rule', 'staff')),
    first_signer text,
    second_signer text,
    hold_reason text,
    attempt integer NOT NULL DEFAULT 0,
    movement_id text,
    closed_at timestamptz,
    paid_at timestamptz,
    UNIQUE (counterparty, currency, number),
    FOREIGN KEY (counterparty, currency) REFERENCES settlement.counterparty,
    FOREIGN KEY (agreement_id, agreement_version) REFERENCES settlement.agreement,
    CONSTRAINT closed_is_complete CHECK (state = 'open' OR (kind IS NOT NULL
        AND cut_at IS NOT NULL AND business_date IS NOT NULL AND lines_hash IS NOT NULL
        AND money_step IS NOT NULL)),
    CONSTRAINT sums_add_up CHECK (state = 'open' OR differs OR payout + carried_out + float_kept =
        gross - fees - taxes - refunds - chargebacks + corrections + carried_in
        + reserve_released - debt_recovered - reserve_kept - charge),
    -- Only a payout at once carries its own destination.
    CONSTRAINT own_destination CHECK ((pay_to IS NULL) = (destination_id IS NULL)
        AND (pay_to IS NULL OR kind = 'instant')),
    CONSTRAINT paid_or_carried CHECK (payout = 0 OR carried_out = 0),
    CONSTRAINT differing_waits CHECK (NOT differs OR state IN ('open', 'closed', 'held')),
    CONSTRAINT decided CHECK (state NOT IN ('approved', 'paying', 'paid', 'failed')
        OR (decided_by IS NOT NULL AND payout > 0)),
    CONSTRAINT rule_is_enough CHECK (decided_by IS DISTINCT FROM 'rule'
        OR (warnings = '{}' AND payout <= money_step)),
    CONSTRAINT two_people CHECK (decided_by IS DISTINCT FROM 'staff'
        OR (first_signer IS NOT NULL AND second_signer IS NOT NULL
            AND first_signer <> second_signer
            AND prepared_by IS DISTINCT FROM first_signer
            AND prepared_by IS DISTINCT FROM second_signer))
);
CREATE UNIQUE INDEX batch_one_open ON settlement.batch (counterparty, currency)
    WHERE state = 'open';
CREATE INDEX batch_by_counterparty ON settlement.batch (counterparty, id);
CREATE INDEX batch_by_party ON settlement.batch (party_id, id);
CREATE INDEX batch_by_state ON settlement.batch (state, cut_at, id);
CREATE INDEX batch_to_take ON settlement.batch (counterparty, currency)
    WHERE state = 'carried' AND carried_into IS NULL;
CREATE INDEX batch_taken ON settlement.batch (carried_into) WHERE carried_into IS NOT NULL;
SELECT kit.keep('settlement.batch', 'state');

CREATE TABLE settlement.batch_line (
    cause_id uuid NOT NULL,
    batch_id text NOT NULL REFERENCES settlement.batch,
    account_id text NOT NULL,
    account_seq bigint NOT NULL CHECK (account_seq > 0),
    movement_id text NOT NULL,
    relates_to text,
    kind text NOT NULL CHECK (kind IN ('payment', 'refund', 'chargeback', 'return', 'fee',
        'commission', 'correction', 'own')),
    reference text NOT NULL,
    order_reference text,
    shop_id text,
    gross bigint NOT NULL,
    fee bigint NOT NULL,
    tax bigint NOT NULL,
    net bigint NOT NULL,
    commission bigint,
    posted_at timestamptz NOT NULL,
    PRIMARY KEY (batch_id, account_seq),
    -- No line is in two batches.
    UNIQUE (account_id, account_seq)
);
SELECT kit.keep('settlement.batch_line', 'history');

CREATE FUNCTION settlement.guard_line() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM 1 FROM settlement.batch b WHERE b.id = NEW.batch_id AND b.state = 'open'
        AND b.account_id = NEW.account_id AND NEW.account_seq >= b.seq_from FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'a line enters only the open batch of its account'
            USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON settlement.batch_line
    FOR EACH ROW EXECUTE FUNCTION settlement.guard_line();

CREATE TABLE settlement.payout (
    cause_id uuid NOT NULL,
    batch_id text NOT NULL REFERENCES settlement.batch,
    attempt integer NOT NULL CHECK (attempt > 0),
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL,
    pay_to text NOT NULL CHECK (pay_to IN ('wallet', 'account')),
    destination_id text NOT NULL,
    outcome text NOT NULL CHECK (outcome IN ('pending', 'completed', 'failed', 'refused')),
    movement_id text,
    reason text,
    returned_at timestamptz,
    PRIMARY KEY (batch_id, attempt),
    CHECK (outcome <> 'completed' OR movement_id IS NOT NULL),
    CHECK (returned_at IS NULL OR outcome = 'completed')
);
-- At most one payout under way or done: no second payment, and no new attempt while the
-- outcome of one is unknown.
CREATE UNIQUE INDEX payout_one_live ON settlement.payout (batch_id)
    WHERE outcome IN ('pending', 'completed');
CREATE INDEX payout_pending ON settlement.payout (batch_id) WHERE outcome = 'pending';
-- One movement answers one payout: a movement that another payout names is not believed.
CREATE UNIQUE INDEX payout_movement ON settlement.payout (movement_id)
    WHERE movement_id IS NOT NULL;
SELECT kit.keep('settlement.payout', 'state');

CREATE FUNCTION settlement.guard_payout() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    b settlement.batch;
    v settlement.agreement;
    wanted text;
BEGIN
    IF TG_OP = 'INSERT' THEN
        SELECT x.* INTO b FROM settlement.batch x WHERE x.id = NEW.batch_id
            AND x.state = 'approved' AND NEW.attempt = x.attempt + 1 AND NEW.amount = x.payout
            AND NEW.currency = x.currency FOR UPDATE;
        IF NOT FOUND OR NEW.outcome <> 'pending' OR NEW.returned_at IS NOT NULL
            OR EXISTS (SELECT 1 FROM settlement.payout p WHERE p.batch_id = NEW.batch_id
                AND p.attempt < NEW.attempt AND p.outcome NOT IN ('failed', 'refused')) THEN
            RAISE EXCEPTION 'a payout is the next attempt of an approved batch, of its amount'
                USING ERRCODE = 'WC003';
        END IF;
        SELECT a.* INTO v FROM settlement.agreement a
            WHERE a.agreement_id = b.agreement_id AND a.version = b.agreement_version;
        -- A payout at once goes where it was confirmed, every other one where the version of
        -- the batch says; an account only if it is registered, not ended and not returned.
        wanted := coalesce(b.pay_to, v.pay_to);
        IF NEW.pay_to IS DISTINCT FROM wanted
            OR (b.destination_id IS NOT NULL AND NEW.destination_id <> b.destination_id)
            OR (wanted = 'wallet' AND b.destination_id IS NULL
                AND NEW.destination_id IS DISTINCT FROM v.destination_id)
            OR (wanted = 'account' AND NOT EXISTS (SELECT 1 FROM settlement.payout_account a
                WHERE a.counterparty = b.counterparty AND a.destination_id = NEW.destination_id
                    AND a.party_id = b.party_id AND NOT a.ended AND NOT a.returned)) THEN
            RAISE EXCEPTION 'a payout goes to the destination of its batch'
                USING ERRCODE = 'WC003';
        END IF;
    ELSIF TG_OP = 'DELETE'
        OR (NEW.batch_id, NEW.attempt, NEW.amount, NEW.currency, NEW.pay_to, NEW.destination_id)
            IS DISTINCT FROM
            (OLD.batch_id, OLD.attempt, OLD.amount, OLD.currency, OLD.pay_to, OLD.destination_id)
        OR (OLD.outcome <> 'pending' AND (NEW.outcome, NEW.movement_id, NEW.reason)
            IS DISTINCT FROM (OLD.outcome, OLD.movement_id, OLD.reason))
        OR (OLD.returned_at IS NOT NULL AND NEW.returned_at IS DISTINCT FROM OLD.returned_at)
        OR (OLD.movement_id IS NOT NULL AND NEW.movement_id IS DISTINCT FROM OLD.movement_id)
    THEN
        RAISE EXCEPTION 'a payout and its outcome do not change' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE OR DELETE ON settlement.payout
    FOR EACH ROW EXECUTE FUNCTION settlement.guard_payout();

CREATE FUNCTION settlement.guard_batch() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    prev settlement.batch;
    n bigint;
    low bigint;
    high bigint;
    total numeric;
    ceiling bigint;
    delay integer;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'a batch stays' USING ERRCODE = 'WC003';
    END IF;
    IF TG_OP = 'INSERT' THEN
        PERFORM 1 FROM settlement.counterparty c WHERE c.counterparty = NEW.counterparty
            AND c.currency = NEW.currency AND c.account_id = NEW.account_id
            AND c.agreement_id = NEW.agreement_id AND c.party_id = NEW.party_id FOR UPDATE;
        IF NOT FOUND THEN
            RAISE EXCEPTION 'a batch is of its counterparty' USING ERRCODE = 'WC003';
        END IF;
        SELECT b.* INTO prev FROM settlement.batch b WHERE b.counterparty = NEW.counterparty
            AND b.currency = NEW.currency ORDER BY b.number DESC LIMIT 1;
        IF NEW.state <> 'open' OR prev.state = 'open'
            OR NEW.number <> coalesce(prev.number, 0) + 1
            OR NEW.seq_from <> coalesce(prev.seq_to + 1, 1) OR NEW.seq_to <> NEW.seq_from - 1
            OR NEW.carried_in <> 0 OR NEW.carried_into IS NOT NULL
            OR NEW.decided_by IS NOT NULL OR NEW.attempt <> 0 THEN
            RAISE EXCEPTION 'a batch follows the one before without gap or overlap'
                USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    -- The one change of a carried batch: the open batch of its pair takes its amount, once.
    IF OLD.state = 'carried' AND OLD.carried_into IS NULL
        AND to_jsonb(NEW) - ARRAY['carried_into', 'cause_id'] = to_jsonb(OLD) - ARRAY['carried_into', 'cause_id']
        AND EXISTS (SELECT 1 FROM settlement.batch b WHERE b.id = NEW.carried_into
            AND b.state = 'open' AND b.counterparty = OLD.counterparty
            AND b.currency = OLD.currency) THEN
        RETURN NEW;
    END IF;
    IF OLD.state IN ('paid', 'carried') THEN
        RAISE EXCEPTION 'a finished batch does not change' USING ERRCODE = 'WC003';
    END IF;
    IF (NEW.id, NEW.number, NEW.counterparty, NEW.currency, NEW.agreement_id,
            NEW.agreement_version, NEW.party_id, NEW.account_id, NEW.seq_from, NEW.carried_into,
            NEW.request_key, NEW.request_content)
        IS DISTINCT FROM (OLD.id, OLD.number, OLD.counterparty, OLD.currency, OLD.agreement_id,
            OLD.agreement_version, OLD.party_id, OLD.account_id, OLD.seq_from, OLD.carried_into,
            OLD.request_key, OLD.request_content)
        OR (OLD.state <> 'open' AND (NEW.kind, NEW.seq_to, NEW.cut_at, NEW.business_date,
            NEW.gross, NEW.fees, NEW.taxes, NEW.refunds, NEW.chargebacks, NEW.corrections,
            NEW.reserve_released, NEW.debt_recovered, NEW.reserve_kept, NEW.charge, NEW.payout,
            NEW.carried_out, NEW.line_count, NEW.lines_hash, NEW.warnings, NEW.money_step,
            NEW.differs, NEW.movements, NEW.prepared_by, NEW.closed_at, NEW.carried_in,
            NEW.pay_to, NEW.destination_id, NEW.float_kept, NEW.delay_bound)
        IS DISTINCT FROM (OLD.kind, OLD.seq_to, OLD.cut_at, OLD.business_date,
            OLD.gross, OLD.fees, OLD.taxes, OLD.refunds, OLD.chargebacks, OLD.corrections,
            OLD.reserve_released, OLD.debt_recovered, OLD.reserve_kept, OLD.charge, OLD.payout,
            OLD.carried_out, OLD.line_count, OLD.lines_hash, OLD.warnings, OLD.money_step,
            OLD.differs, OLD.movements, OLD.prepared_by, OLD.closed_at, OLD.carried_in,
            OLD.pay_to, OLD.destination_id, OLD.float_kept, OLD.delay_bound)) THEN
        RAISE EXCEPTION 'what a batch holds is fixed at its cut-off' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'open' AND NEW.state <> 'open' THEN
        SELECT a.float_ceiling, a.delay_days INTO ceiling, delay FROM settlement.agreement a
            WHERE a.agreement_id = NEW.agreement_id AND a.version = NEW.agreement_version;
        -- Nothing leaves before it is as old as agreed: the bound is that many days back,
        -- none of them shorter than 23 hours, and no line is as young as the bound.
        IF delay > 0 AND (NEW.delay_bound IS NULL
            OR NEW.delay_bound > transaction_timestamp() - make_interval(hours => 23 * (delay - 1))
            OR EXISTS (SELECT 1 FROM settlement.batch_line l
                WHERE l.batch_id = NEW.id AND l.posted_at >= NEW.delay_bound)) THEN
            RAISE EXCEPTION 'a line is younger than the bound of its batch'
                USING ERRCODE = 'WC003';
        END IF;
        -- No float is taken below its ceiling, and none is kept where none was agreed or the
        -- contract has ended.
        IF NEW.float_kept > (CASE WHEN NEW.kind = 'closing' THEN 0
                ELSE coalesce(ceiling, 0) END)
            OR (NEW.payout > 0 AND NEW.kind <> 'closing' AND NEW.float_kept
                <> coalesce(ceiling, 0)) THEN
            RAISE EXCEPTION 'the float stays up to its ceiling' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    IF NEW.state = OLD.state THEN
        IF OLD.state <> 'open' AND (NEW.decided_by, NEW.first_signer, NEW.second_signer,
                NEW.attempt, NEW.movement_id, NEW.paid_at)
            IS DISTINCT FROM (OLD.decided_by, OLD.first_signer, OLD.second_signer,
                OLD.attempt, OLD.movement_id, OLD.paid_at) THEN
            RAISE EXCEPTION 'a decision changes only with the state' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (OLD.state, NEW.state) NOT IN (('open', 'closed'), ('closed', 'carried'),
            ('closed', 'approved'), ('closed', 'held'), ('held', 'approved'),
            ('held', 'carried'), ('approved', 'held'), ('approved', 'paying'),
            ('paying', 'paid'), ('paying', 'failed'), ('failed', 'approved'),
            ('failed', 'carried'))
        OR (OLD.state = 'held' AND NEW.decided_by IS DISTINCT FROM 'staff')
        OR (OLD.state = 'closed' AND NEW.state = 'approved'
            AND NEW.decided_by IS DISTINCT FROM 'rule')
        OR (NEW.state = 'held' AND NEW.decided_by IS NOT NULL)
        OR (OLD.state <> 'held' AND OLD.state <> 'closed' AND NEW.state <> 'held'
            AND (NEW.decided_by, NEW.first_signer, NEW.second_signer)
                IS DISTINCT FROM (OLD.decided_by, OLD.first_signer, OLD.second_signer))
        OR NEW.attempt <> OLD.attempt + (NEW.state = 'paying')::integer THEN
        RAISE EXCEPTION 'the batch does not go this way' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'open' AND NEW.carried_in <> (SELECT coalesce(sum(
            c.payout + c.charge + c.carried_out), 0) FROM settlement.batch c
            WHERE c.carried_into = NEW.id)
        + coalesce((SELECT p.float_kept FROM settlement.batch p
            WHERE p.counterparty = NEW.counterparty AND p.currency = NEW.currency
            AND p.number = NEW.number - 1), 0) THEN
        RAISE EXCEPTION 'what is carried in is what was carried' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'open' THEN
        SELECT count(*), min(l.account_seq), max(l.account_seq),
            coalesce(sum(l.net) FILTER (WHERE l.kind <> 'own'), 0)
        INTO n, low, high, total FROM settlement.batch_line l WHERE l.batch_id = NEW.id;
        IF n <> NEW.line_count OR (NOT NEW.differs AND (n <> NEW.seq_to - NEW.seq_from + 1
            OR (n > 0 AND (low <> NEW.seq_from OR high <> NEW.seq_to))
            OR total <> NEW.gross - NEW.fees - NEW.taxes - NEW.refunds - NEW.chargebacks
                + NEW.corrections)) OR NEW.seq_to < coalesce(high, NEW.seq_from - 1) THEN
            RAISE EXCEPTION 'the sums are not those of the lines' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    -- A new attempt and a carry need the proof that the one before was not executed, and
    -- that no other attempt is under way or done.
    IF OLD.state = 'failed' AND (NOT EXISTS (SELECT 1 FROM settlement.payout p
            WHERE p.batch_id = NEW.id AND p.attempt = OLD.attempt
            AND p.outcome IN ('failed', 'refused'))
        OR EXISTS (SELECT 1 FROM settlement.payout p WHERE p.batch_id = NEW.id
            AND p.outcome IN ('pending', 'completed'))) THEN
        RAISE EXCEPTION 'the last attempt has not failed' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'paid' AND NOT EXISTS (SELECT 1 FROM settlement.payout p
            WHERE p.batch_id = NEW.id AND p.attempt = NEW.attempt
            AND p.movement_id = NEW.movement_id) THEN
        RAISE EXCEPTION 'a paid batch names the movement of its payout' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state IN ('paying', 'paid', 'failed') AND NOT EXISTS (SELECT 1
            FROM settlement.payout p WHERE p.batch_id = NEW.id AND p.attempt = NEW.attempt
            AND CASE NEW.state WHEN 'paying' THEN p.outcome = 'pending'
                WHEN 'paid' THEN p.outcome = 'completed'
                ELSE p.outcome IN ('failed', 'refused') END) THEN
        RAISE EXCEPTION 'the state of a payout follows its outcome' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE OR DELETE ON settlement.batch
    FOR EACH ROW EXECUTE FUNCTION settlement.guard_batch();

CREATE TABLE settlement.reserve_item (
    cause_id uuid NOT NULL,
    batch_id text PRIMARY KEY REFERENCES settlement.batch,
    counterparty text NOT NULL,
    currency text NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    used bigint NOT NULL DEFAULT 0 CHECK (used BETWEEN 0 AND amount),
    release_on date NOT NULL,
    released_in text REFERENCES settlement.batch
);
CREATE INDEX reserve_open ON settlement.reserve_item (counterparty, currency, release_on)
    WHERE released_in IS NULL;
SELECT kit.keep('settlement.reserve_item', 'state');

CREATE FUNCTION settlement.guard_reserve() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' OR OLD.released_in IS NOT NULL OR NEW.used < OLD.used
        OR (NEW.batch_id, NEW.counterparty, NEW.currency, NEW.amount, NEW.release_on)
            IS DISTINCT FROM
            (OLD.batch_id, OLD.counterparty, OLD.currency, OLD.amount, OLD.release_on) THEN
        RAISE EXCEPTION 'a part of the reserve is released once' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE OR DELETE ON settlement.reserve_item
    FOR EACH ROW EXECUTE FUNCTION settlement.guard_reserve();

-- Which entries of the register of the guard belong to whom. The number of an account stands
-- only there; whether it can be used is asked there each time.
CREATE TABLE settlement.payout_account (
    cause_id uuid NOT NULL,
    counterparty text NOT NULL,
    destination_id text NOT NULL CHECK (destination_id ~ '^[A-Za-z0-9_.-]{1,64}$'),
    party_id text NOT NULL,
    registered_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    ended boolean NOT NULL DEFAULT false,
    returned boolean NOT NULL DEFAULT false,
    PRIMARY KEY (counterparty, destination_id)
);
CREATE INDEX payout_account_newest ON settlement.payout_account
    (counterparty, registered_at DESC);
SELECT kit.keep('settlement.payout_account', 'state');

CREATE FUNCTION settlement.guard_account() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' OR (NEW.counterparty, NEW.destination_id, NEW.party_id)
            IS DISTINCT FROM (OLD.counterparty, OLD.destination_id, OLD.party_id) THEN
        RAISE EXCEPTION 'an account stays with its owner' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE OR DELETE ON settlement.payout_account
    FOR EACH ROW EXECUTE FUNCTION settlement.guard_account();

CREATE TABLE settlement.exception (
    cause_id uuid NOT NULL,
    batch_id text PRIMARY KEY REFERENCES settlement.batch,
    kind text NOT NULL CHECK (kind = 'batch_differs'),
    opened_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
SELECT kit.keep('settlement.exception', 'history');

CREATE TABLE settlement.request (
    cause_id uuid NOT NULL,
    caller text NOT NULL CHECK (caller ~ '^[A-Za-z0-9_.:-]{1,100}$'),
    operation text NOT NULL CHECK (operation ~ '^[A-Za-z]{1,40}$'),
    key text NOT NULL CHECK (key ~ '^[0-9a-f-]{36}$'),
    content text NOT NULL,
    answer text NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('settlement.request', 'history');

-- Takes a key and holds it until the transaction ends. A function, so that the answer is read
-- after the wait, not as it was before the first holder stored it.
CREATE FUNCTION settlement.take_key(
    p_caller text, p_operation text, p_key text, p_content text,
    OUT outcome text, OUT first_answer text
) LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found settlement.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7370, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM settlement.request r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = p_content THEN 'SAME' ELSE 'REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END;
$$;
GRANT EXECUTE ON FUNCTION settlement.take_key(text, text, text, text) TO settlement_write;

CREATE FUNCTION settlement.instant(p timestamptz) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT to_char(p AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
$$;

CREATE FUNCTION settlement.money(p_currency text, p_units bigint) RETURNS jsonb
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('currencyCode', p_currency, 'minorUnits', p_units::text)
$$;

-- A batch as the interface writes it.
CREATE FUNCTION settlement.batch_json(b settlement.batch) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object(
        'id', b.id, 'agreementId', b.agreement_id, 'agreementVersion', b.agreement_version,
        'counterparty', b.counterparty, 'partyId', b.party_id, 'currency', b.currency,
        'kind', 'SETTLEMENT_BATCH_KIND_' || upper(coalesce(b.kind, 'regular')),
        'accountId', b.account_id, 'seqFrom', b.seq_from::text, 'seqTo', b.seq_to::text,
        'cutAt', settlement.instant(b.cut_at), 'businessDate', b.business_date::text,
        'lineCount', b.line_count, 'linesHash', encode(b.lines_hash, 'hex'),
        'warnings', to_jsonb(b.warnings), 'attempt', b.attempt,
        -- While it is paying, the movement of the payout under way.
        'movementId', coalesce(b.movement_id, (SELECT p.movement_id FROM settlement.payout p
            WHERE p.batch_id = b.id AND p.attempt = b.attempt)),
        'state', 'SETTLEMENT_BATCH_STATE_' || upper(b.state),
        'closedAt', settlement.instant(b.closed_at), 'paidAt', settlement.instant(b.paid_at))
    || jsonb_build_object(
        'gross', settlement.money(b.currency, b.gross),
        'fees', settlement.money(b.currency, b.fees),
        'taxes', settlement.money(b.currency, b.taxes),
        'refunds', settlement.money(b.currency, b.refunds),
        'chargebacks', settlement.money(b.currency, b.chargebacks),
        'corrections', settlement.money(b.currency, b.corrections),
        'carriedIn', settlement.money(b.currency, b.carried_in),
        'reserveReleased', settlement.money(b.currency, b.reserve_released),
        'debtRecovered', settlement.money(b.currency, b.debt_recovered),
        'reserveKept', settlement.money(b.currency, b.reserve_kept),
        'charge', settlement.money(b.currency, b.charge),
        'payout', settlement.money(b.currency, b.payout),
        'carriedOut', settlement.money(b.currency, b.carried_out + b.float_kept)))
$$;

GRANT EXECUTE ON FUNCTION settlement.instant(timestamptz), settlement.money(text, bigint),
    settlement.batch_json(settlement.batch) TO settlement_write, settlement_read;

-- Row locks, in this order: the counterparty first, then batches by their ID.
CREATE FUNCTION settlement.lock_counterparty(p_counterparty text, p_currency text)
RETURNS SETOF settlement.counterparty
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    SELECT c.* FROM settlement.counterparty c
    WHERE c.counterparty = p_counterparty AND c.currency = p_currency FOR UPDATE
$$;

CREATE FUNCTION settlement.lock_batches(p_ids text) RETURNS SETOF settlement.batch
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    SELECT b.* FROM settlement.batch b
    WHERE b.id IN (SELECT jsonb_array_elements_text(p_ids::jsonb))
    ORDER BY b.id FOR UPDATE
$$;

GRANT EXECUTE ON FUNCTION settlement.lock_counterparty(text, text),
    settlement.lock_batches(text) TO settlement_write;
