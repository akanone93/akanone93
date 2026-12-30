-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Schema and roles. Each table that follows is registered with kit.keep, which
-- gives the rights of the roles; rules that protect money are constraints here.

SELECT kit.add_module('agents');
SELECT kit.add_part('agents', '{agents}', '{}');

-- Every ID is kept in its text form with its prefix, so that no ID of one kind stands for one of
-- another. Money is minor units with its currency.

CREATE TABLE agents.request (
    caller text NOT NULL CHECK (caller ~ '^[A-Za-z0-9_.:-]{1,100}$'),
    operation text NOT NULL CHECK (operation ~ '^[A-Za-z]{1,40}$'),
    key uuid NOT NULL,
    -- The hash of the request: it can hold a name, which this table does not.
    content bytea NOT NULL CHECK (length(content) = 32),
    answer text NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('agents.request', 'history');

CREATE TABLE agents.agent (
    cause_id uuid NOT NULL,
    row_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    application_id text NOT NULL UNIQUE CHECK (application_id ~ '^app_[0-9a-z]{26}$'),
    class_code text NOT NULL,
    super_agent_id text CHECK (super_agent_id ~ '^pty_[0-9a-z]{26}$'),
    state text NOT NULL CHECK (state IN ('applied', 'checking', 'approved', 'training',
        'active', 'suspended', 'terminating', 'terminated')),
    reason_code text,
    exclusive boolean NOT NULL,
    payout_rhythm text NOT NULL CHECK (payout_rhythm IN ('instant', 'daily', 'monthly')),
    payout_account_ref text CHECK (payout_account_ref ~ '^xac_[0-9a-z]{26}$'),
    prepared_by text[] NOT NULL DEFAULT '{}',
    suitability_passed boolean NOT NULL DEFAULT false,
    contract_version text,
    contract_accepted_at timestamptz,
    contract_approved_by text[] NOT NULL DEFAULT '{}',
    approved_at timestamptz,
    deposit_wallet_id text CHECK (deposit_wallet_id ~ '^wal_[0-9a-z]{26}$'),
    deposit_minor bigint CHECK (deposit_minor > 0),
    deposit_currency text CHECK (deposit_currency ~ '^[A-Z]{3}$'),
    training_passed_at timestamptz,
    training_due_at timestamptz,
    -- The due date that was reminded of, and the one release of the deposit (AGT-006, AGT-009).
    training_reminded_for timestamptz,
    deposit_returned_at timestamptz,
    lifted_by text[],
    etag bigint NOT NULL DEFAULT 1,
    CHECK (super_agent_id IS DISTINCT FROM party_id),
    CHECK ((deposit_minor IS NULL) = (deposit_currency IS NULL)),
    -- Approved and later: an accepted contract, signed by two persons of whom neither prepared it.
    CHECK (state NOT IN ('approved', 'training', 'active', 'suspended') OR (
        suitability_passed AND contract_accepted_at IS NOT NULL
        AND cardinality(contract_approved_by) = 2
        AND contract_approved_by[1] <> contract_approved_by[2]
        AND NOT contract_approved_by && prepared_by)),
    CHECK (state NOT IN ('active', 'suspended') OR training_passed_at IS NOT NULL)
);
CREATE UNIQUE INDEX agent_one_record ON agents.agent (party_id) WHERE state <> 'terminated';
CREATE INDEX agent_by_party ON agents.agent (party_id, row_id);
CREATE INDEX agent_by_class ON agents.agent (class_code, row_id);
CREATE INDEX agent_by_due ON agents.agent (training_due_at) WHERE training_due_at IS NOT NULL;
CREATE INDEX agent_deposit_held ON agents.agent (row_id) WHERE state = 'terminating'
    AND deposit_wallet_id IS NOT NULL AND deposit_returned_at IS NULL;
CREATE INDEX agent_by_state ON agents.agent (state, approved_at);
CREATE INDEX agent_by_super ON agents.agent (super_agent_id) WHERE super_agent_id IS NOT NULL;

CREATE FUNCTION agents.guard_agent() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'applied' THEN
            RAISE EXCEPTION 'an agent record begins applied' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.party_id <> OLD.party_id OR NEW.application_id <> OLD.application_id
        OR OLD.state = 'terminated'
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (
            ('applied', 'checking'), ('applied', 'terminated'), ('checking', 'approved'),
            ('checking', 'terminated'), ('approved', 'training'), ('training', 'active'),
            ('active', 'suspended'), ('suspended', 'active'), ('approved', 'terminating'),
            ('training', 'terminating'), ('active', 'terminating'),
            ('suspended', 'terminating'), ('terminating', 'terminated'))) THEN
        RAISE EXCEPTION 'this change of an agent is not allowed' USING ERRCODE = 'WC003';
    ELSIF OLD.state = 'suspended' AND NEW.state = 'active' AND (
        cardinality(NEW.lifted_by) IS DISTINCT FROM 2
        OR NEW.lifted_by[1] = NEW.lifted_by[2]) THEN
        RAISE EXCEPTION 'two persons lift a suspension' USING ERRCODE = 'WC003';
    ELSIF NOT OLD.prepared_by <@ NEW.prepared_by
        OR (OLD.state NOT IN ('applied', 'checking')
            AND NEW.contract_approved_by <> OLD.contract_approved_by) THEN
        RAISE EXCEPTION 'who prepared and who approved stays' USING ERRCODE = 'WC003';
    ELSIF OLD.state = 'checking' AND NEW.state = 'approved' AND (
        EXISTS (SELECT FROM agents.visit AS v
            WHERE v.agent_row = NEW.row_id AND v.staff_id = ANY (NEW.contract_approved_by))
        OR EXISTS (SELECT FROM agents.suitability_check AS c
            WHERE c.agent_row = NEW.row_id AND c.staff_id = ANY (NEW.contract_approved_by))) THEN
        RAISE EXCEPTION 'nobody approves the own preparation' USING ERRCODE = 'WC003';
    END IF;
    -- A deposit is released once, and only for a record that ends.
    IF TG_OP = 'UPDATE' AND NEW.deposit_returned_at IS DISTINCT FROM OLD.deposit_returned_at
        AND (OLD.deposit_returned_at IS NOT NULL OR NEW.state <> 'terminating') THEN
        RAISE EXCEPTION 'a deposit is released once, at the end' USING ERRCODE = 'WC003';
    END IF;
    -- Each suspension needs its own two persons.
    IF TG_OP = 'UPDATE' AND NEW.state = 'suspended' AND OLD.state <> 'suspended' THEN
        NEW.lifted_by := NULL;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_agent BEFORE INSERT OR UPDATE ON agents.agent
    FOR EACH ROW EXECUTE FUNCTION agents.guard_agent();
SELECT kit.keep('agents.agent', 'state');

CREATE SEQUENCE agents.outlet_number START 100000 MAXVALUE 9999999;

-- A number that was never used before, with its check digit (Luhn).
CREATE FUNCTION agents.next_number() RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    base text := nextval('agents.outlet_number')::text;
    total integer := 0;
    digit integer;
BEGIN
    FOR place IN 1..length(base) LOOP
        digit := substr(base, length(base) - place + 1, 1)::integer;
        IF place % 2 = 1 THEN
            digit := digit * 2;
            IF digit > 9 THEN digit := digit - 9; END IF;
        END IF;
        total := total + digit;
    END LOOP;
    RETURN base || ((10 - total % 10) % 10)::text;
END $$;

CREATE TABLE agents.outlet (
    cause_id uuid NOT NULL,
    outlet_id text PRIMARY KEY CHECK (outlet_id ~ '^agt_[0-9a-z]{26}$'),
    agent_row bigint NOT NULL REFERENCES agents.agent,
    agent_id text NOT NULL,
    number text NOT NULL UNIQUE CHECK (number ~ '^[0-9]{6,8}$'),
    public_name text NOT NULL CHECK (length(public_name) BETWEEN 1 AND 100),
    address_text text NOT NULL CHECK (length(address_text) BETWEEN 1 AND 300),
    location jsonb NOT NULL,
    services text[] NOT NULL,
    hours jsonb NOT NULL,
    accessible boolean NOT NULL,
    languages text[] NOT NULL,
    ussd_phone_ref text,
    state text NOT NULL CHECK (state IN
        ('setup', 'open', 'paused', 'closed_temporarily', 'suspended', 'closed')),
    reason_code text,
    state_until timestamptz,
    cash_class text NOT NULL DEFAULT 'yes' CHECK (cash_class IN ('yes', 'limited', 'no')),
    float_wallet_id text UNIQUE CHECK (float_wallet_id ~ '^wal_[0-9a-z]{26}$'),
    float_restricted boolean NOT NULL DEFAULT false,
    float_warned boolean NOT NULL DEFAULT false,
    suspended_with_agent boolean NOT NULL DEFAULT false,
    move_address text,
    move_location jsonb,
    lifted_by text[]
);
CREATE INDEX outlet_by_agent ON agents.outlet (agent_row, outlet_id);
CREATE INDEX outlet_by_agent_id ON agents.outlet (agent_id, outlet_id);
CREATE INDEX outlet_due ON agents.outlet (state_until) WHERE state IN
    ('paused', 'closed_temporarily');

CREATE TABLE agents.outlet_device (
    cause_id uuid NOT NULL,
    binding_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    device_id text NOT NULL CHECK (device_id ~ '^dev_[0-9a-z]{26}$'),
    outlet_id text NOT NULL REFERENCES agents.outlet,
    bound_by text NOT NULL,
    bound_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    unbound_at timestamptz
);
-- One device is bound to one outlet at a time (AGT-020).
CREATE UNIQUE INDEX device_bound_once ON agents.outlet_device (device_id) WHERE unbound_at IS NULL;
CREATE INDEX device_by_outlet ON agents.outlet_device (outlet_id) WHERE unbound_at IS NULL;

CREATE FUNCTION agents.guard_binding() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.unbound_at IS NOT NULL OR NEW.device_id <> OLD.device_id
        OR NEW.outlet_id <> OLD.outlet_id THEN
        RAISE EXCEPTION 'a binding only ends' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_binding BEFORE UPDATE ON agents.outlet_device
    FOR EACH ROW EXECUTE FUNCTION agents.guard_binding();
SELECT kit.keep('agents.outlet_device', 'state');

CREATE TABLE agents.shift (
    cause_id uuid NOT NULL,
    shift_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    outlet_id text NOT NULL REFERENCES agents.outlet,
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    device_id text NOT NULL CHECK (device_id ~ '^dev_[0-9a-z]{26}$'),
    opened_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    closed_at timestamptz,
    close_state text CHECK (close_state IN ('counted', 'unconfirmed')),
    CHECK ((closed_at IS NULL) = (close_state IS NULL))
);
-- One open shift for each person.
CREATE UNIQUE INDEX shift_one_open ON agents.shift (party_id) WHERE closed_at IS NULL;
CREATE INDEX shift_open_by_device ON agents.shift (device_id, outlet_id) WHERE closed_at IS NULL;

CREATE FUNCTION agents.guard_shift() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.closed_at IS NOT NULL OR NEW.outlet_id <> OLD.outlet_id
        OR NEW.party_id <> OLD.party_id OR NEW.device_id <> OLD.device_id THEN
        RAISE EXCEPTION 'a closed shift stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_shift BEFORE UPDATE ON agents.shift
    FOR EACH ROW EXECUTE FUNCTION agents.guard_shift();
SELECT kit.keep('agents.shift', 'state');

-- Whoever unbinds a device, its open shift waits for counting from then on (AGT-026).
CREATE FUNCTION agents.close_shifts() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE agents.shift SET closed_at = NEW.unbound_at, close_state = 'unconfirmed'
    WHERE device_id = NEW.device_id AND outlet_id = NEW.outlet_id AND closed_at IS NULL;
    RETURN NEW;
END $$;
CREATE TRIGGER close_shifts AFTER UPDATE ON agents.outlet_device
    FOR EACH ROW WHEN (OLD.unbound_at IS NULL AND NEW.unbound_at IS NOT NULL)
    EXECUTE FUNCTION agents.close_shifts();

CREATE TABLE agents.outlet_code (
    cause_id uuid NOT NULL,
    code_id text PRIMARY KEY CHECK (code_id ~ '^qrc_[0-9a-z]{26}$'),
    outlet_id text NOT NULL REFERENCES agents.outlet,
    issued_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    voided_at timestamptz
);
CREATE UNIQUE INDEX code_one_live ON agents.outlet_code (outlet_id) WHERE voided_at IS NULL;
SELECT kit.keep('agents.outlet_code', 'state');

CREATE TABLE agents.visit (
    cause_id uuid NOT NULL,
    visit_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    agent_row bigint NOT NULL REFERENCES agents.agent,
    outlet_id text REFERENCES agents.outlet,
    kind text NOT NULL CHECK (kind IN ('approval', 'routine', 'complaint', 'move')),
    result text NOT NULL CHECK (result IN ('planned', 'passed', 'failed')),
    planned_date date NOT NULL,
    staff_id text NOT NULL,
    photographs text[] NOT NULL,
    located boolean NOT NULL,
    note_ref text,
    at timestamptz NOT NULL DEFAULT clock_timestamp(),
    -- A visit that passed has its photographs and coordinates (AGT-003).
    CHECK (result <> 'passed' OR (cardinality(photographs) > 0 AND located))
);
CREATE INDEX visit_by_agent ON agents.visit (agent_row, kind, at);
CREATE INDEX visit_by_outlet ON agents.visit (outlet_id, at);
SELECT kit.keep('agents.visit', 'history');

CREATE TABLE agents.suitability_check (
    cause_id uuid NOT NULL,
    entry_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    agent_row bigint NOT NULL REFERENCES agents.agent,
    check_code text NOT NULL,
    passed boolean NOT NULL,
    staff_id text NOT NULL,
    at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX check_by_agent ON agents.suitability_check (agent_row);
SELECT kit.keep('agents.suitability_check', 'history');

CREATE TABLE agents.assistant (
    cause_id uuid NOT NULL,
    outlet_id text NOT NULL REFERENCES agents.outlet,
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    rights text[] NOT NULL CHECK (rights <@ ARRAY['cash', 'assist', 'float', 'view', 'manage']),
    limit_per_service bigint NOT NULL CHECK (limit_per_service >= 0),
    limit_per_day bigint NOT NULL CHECK (limit_per_day >= limit_per_service),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    working_hours jsonb NOT NULL,
    active boolean NOT NULL,
    PRIMARY KEY (outlet_id, party_id)
);
CREATE INDEX assistant_by_party ON agents.assistant (party_id);

CREATE FUNCTION agents.guard_assistant() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT FROM agents.outlet AS o
        WHERE o.outlet_id = NEW.outlet_id AND o.agent_id = NEW.party_id) THEN
        RAISE EXCEPTION 'an agent is no own assistant' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_assistant BEFORE INSERT OR UPDATE ON agents.assistant
    FOR EACH ROW EXECUTE FUNCTION agents.guard_assistant();
SELECT kit.keep('agents.assistant', 'state');

CREATE FUNCTION agents.guard_outlet() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'setup' THEN
            RAISE EXCEPTION 'an outlet begins in setup' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.agent_row <> OLD.agent_row OR NEW.agent_id <> OLD.agent_id
        OR NEW.number <> OLD.number OR OLD.state = 'closed'
        OR (NEW.state <> OLD.state AND NOT (NEW.state = 'closed'
            OR (NEW.state = 'suspended')
            OR (OLD.state, NEW.state) IN (('setup', 'open'), ('open', 'paused'),
                ('paused', 'open'), ('open', 'closed_temporarily'),
                ('paused', 'closed_temporarily'), ('closed_temporarily', 'open'),
                ('suspended', 'open'), ('suspended', 'setup')))) THEN
        RAISE EXCEPTION 'this change of an outlet is not allowed' USING ERRCODE = 'WC003';
    END IF;
    -- The old place stays until a move that was asked for is decided (AGT-024).
    IF NEW.location <> OLD.location AND NEW.location IS DISTINCT FROM OLD.move_location THEN
        RAISE EXCEPTION 'a place changes only by a move' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'suspended' AND NEW.state IN ('open', 'setup') AND (
        cardinality(NEW.lifted_by) IS DISTINCT FROM 2
        OR NEW.lifted_by[1] = NEW.lifted_by[2]) THEN
        RAISE EXCEPTION 'two persons lift a suspension' USING ERRCODE = 'WC003';
    END IF;
    -- Open needs an active agent, a bound device, a code and a visit of the place.
    IF OLD.state = 'setup' AND NEW.state = 'open' AND NOT (
        EXISTS (SELECT FROM agents.agent AS a
            WHERE a.row_id = NEW.agent_row AND a.state = 'active')
        AND EXISTS (SELECT FROM agents.outlet_device AS d
            WHERE d.outlet_id = NEW.outlet_id AND d.unbound_at IS NULL)
        AND EXISTS (SELECT FROM agents.outlet_code AS c
            WHERE c.outlet_id = NEW.outlet_id AND c.voided_at IS NULL)
        AND EXISTS (SELECT FROM agents.visit AS v
            WHERE v.outlet_id = NEW.outlet_id AND v.result = 'passed')) THEN
        RAISE EXCEPTION 'the outlet is not ready' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'suspended' AND OLD.state <> 'suspended' THEN
        NEW.lifted_by := NULL;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_outlet BEFORE INSERT OR UPDATE ON agents.outlet
    FOR EACH ROW EXECUTE FUNCTION agents.guard_outlet();
SELECT kit.keep('agents.outlet', 'state');

CREATE TABLE agents.training_attempt (
    cause_id uuid NOT NULL,
    attempt_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    party_id text NOT NULL,
    course_version text NOT NULL,
    score integer NOT NULL CHECK (score BETWEEN 0 AND 100),
    passed boolean NOT NULL,
    at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp())
);
CREATE INDEX attempt_by_party ON agents.training_attempt (party_id, attempt_id);
SELECT kit.keep('agents.training_attempt', 'history');

-- When an agent was first told that its class narrows (AGT-013).
CREATE TABLE agents.class_notice (
    cause_id uuid NOT NULL,
    agent_row bigint NOT NULL REFERENCES agents.agent,
    class_code text NOT NULL,
    from_at timestamptz NOT NULL,
    shown_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    PRIMARY KEY (agent_row, class_code, from_at)
);
SELECT kit.keep('agents.class_notice', 'history');

-- The change of the float by each movement, once (AGT-030, AGT-031).
CREATE TABLE agents.float_flow (
    cause_id uuid NOT NULL,
    movement_id text PRIMARY KEY CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    outlet_id text NOT NULL REFERENCES agents.outlet,
    at timestamptz NOT NULL,
    net_minor bigint NOT NULL
);
CREATE INDEX flow_by_outlet ON agents.float_flow (outlet_id, at);
SELECT kit.keep('agents.float_flow', 'history');

-- Nobody else uses this key until the end of the transaction. Answers NEW, SAME with the first
-- answer, or KEY_REUSED.
CREATE FUNCTION agents.take_key(
    p_caller text, p_operation text, p_key uuid, p_content text,
    OUT outcome text, OUT first_answer text
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found agents.request;
BEGIN
    PERFORM pg_advisory_xact_lock(7322, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    SELECT r.* INTO found FROM agents.request AS r
    WHERE r.caller = p_caller AND r.operation = p_operation AND r.key = p_key;
    outcome := CASE WHEN found.key IS NULL THEN 'NEW'
        WHEN found.content = sha256(convert_to(p_content, 'UTF8')) THEN 'SAME' ELSE 'KEY_REUSED' END;
    first_answer := CASE outcome WHEN 'SAME' THEN found.answer END;
END $$;

CREATE FUNCTION agents.moment(p_at timestamptz) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT to_char(p_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"');
$$;

-- The records as the interface writes them.
CREATE FUNCTION agents.record_json(p_row bigint) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object(
        'agentId', a.party_id, 'applicationId', a.application_id, 'classCode', a.class_code,
        'superAgentId', a.super_agent_id, 'state', 'AGENT_STATE_' || upper(a.state),
        'reasonCode', a.reason_code, 'exclusive', a.exclusive,
        'contractVersion', a.contract_version,
        'contractAcceptedAt', agents.moment(a.contract_accepted_at),
        'contractApprovedBy', to_jsonb(a.contract_approved_by),
        'depositWalletId', a.deposit_wallet_id,
        'depositRequired', CASE WHEN a.deposit_minor IS NOT NULL THEN jsonb_build_object(
            'currencyCode', a.deposit_currency, 'minorUnits', a.deposit_minor::text) END,
        'trainingPassedAt', agents.moment(a.training_passed_at),
        'trainingDueAt', agents.moment(a.training_due_at),
        'payoutRhythm', 'AGENT_PAYOUT_RHYTHM_' || upper(a.payout_rhythm),
        'payoutAccountRef', a.payout_account_ref,
        'outletIds', (SELECT coalesce(jsonb_agg(o.outlet_id ORDER BY o.outlet_id), '[]')
            FROM agents.outlet AS o WHERE o.agent_row = a.row_id),
        'etag', a.etag::text))::text
    FROM agents.agent AS a WHERE a.row_id = p_row;
$$;

CREATE FUNCTION agents.outlet_json(p_outlet text) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object(
        'outletId', o.outlet_id, 'agentId', o.agent_id, 'number', o.number,
        'publicName', o.public_name, 'addressText', o.address_text, 'location', o.location,
        'services', (SELECT coalesce(jsonb_agg('AGENT_SERVICE_KIND_' || upper(s)), '[]')
            FROM unnest(o.services) AS s),
        'hours', o.hours, 'accessible', o.accessible, 'languages', to_jsonb(o.languages),
        'ussdPhoneRef', o.ussd_phone_ref, 'state', 'AGENT_OUTLET_STATE_' || upper(o.state),
        'reasonCode', o.reason_code, 'stateUntil', agents.moment(o.state_until),
        'cashClass', 'AGENT_CASH_CLASS_' || upper(o.cash_class),
        'floatWalletId', o.float_wallet_id,
        'moveRequested', o.move_location IS NOT NULL))::text
    FROM agents.outlet AS o WHERE o.outlet_id = p_outlet;
$$;

GRANT EXECUTE ON FUNCTION agents.next_number(), agents.take_key(text, text, uuid, text),
    agents.moment(timestamptz), agents.record_json(bigint), agents.outlet_json(text)
    TO agents_write;
GRANT EXECUTE ON FUNCTION agents.moment(timestamptz), agents.record_json(bigint),
    agents.outlet_json(text) TO agents_read;

-- One person at a time counts and adds, until the transaction ends.
CREATE FUNCTION agents.lock_party(p_party text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7323, hashtext(p_party));
    RETURN p_party;
END $$;
GRANT EXECUTE ON FUNCTION agents.lock_party(text) TO agents_write;

-- The row stays locked until the transaction ends; the state is the one after the wait.
CREATE FUNCTION agents.lock_agent(p_row bigint) RETURNS text
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT a.state FROM agents.agent AS a WHERE a.row_id = p_row FOR UPDATE;
$$;
CREATE FUNCTION agents.lock_outlet(p_outlet text) RETURNS text
LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT o.state FROM agents.outlet AS o WHERE o.outlet_id = p_outlet FOR UPDATE;
$$;
GRANT EXECUTE ON FUNCTION agents.lock_agent(bigint), agents.lock_outlet(text) TO agents_write;
