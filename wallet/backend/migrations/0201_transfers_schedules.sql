-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Schedules and their runs (TRF-040 to TRF-050). One row for each schedule and due date,
-- terms that change only with a new approval and mandate, and an attempt that is stored
-- before movement is asked, all held here.

CREATE TABLE transfer.schedule (
    cause_id uuid NOT NULL,
    id text PRIMARY KEY CHECK (id ~ '^sch_[0-9a-z]{26}$'),
    party_id text NOT NULL CHECK (party_id ~ '^pty_[0-9a-z]{26}$'),
    source_wallet_id text NOT NULL CHECK (source_wallet_id ~ '^wal_[0-9a-z]{26}$'),
    payee_id text NOT NULL REFERENCES transfer.payee (id),
    -- The wallet or the saved account outside that the approval names.
    target_ref text NOT NULL CHECK (target_ref ~ '^(wal|xac)_[0-9a-z]{26}$'),
    amount bigint NOT NULL CHECK (amount > 0),
    amount_limit bigint NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    frequency text NOT NULL CHECK (frequency IN ('once', 'daily', 'weekly', 'monthly', 'yearly')),
    start_date date NOT NULL,
    month_day integer CHECK (month_day BETWEEN 1 AND 32),
    end_date date,
    count integer CHECK (count > 0),
    day_rule text NOT NULL CHECK (day_rule IN ('before', 'after', 'same_day')),
    approval_id text NOT NULL CHECK (approval_id ~ '^apr_[0-9a-z]{26}$'),
    mandate_id text UNIQUE CHECK (mandate_id ~ '^mnd_[0-9a-z]{26}$'),
    mandate_active boolean NOT NULL DEFAULT false,
    mandate_ended boolean NOT NULL DEFAULT false,
    state text NOT NULL DEFAULT 'active'
        CHECK (state IN ('active', 'paused', 'cancelled', 'finished')),
    pause_reason text CHECK (pause_reason ~ '^[a-z_]{1,40}$'),
    failures integer NOT NULL DEFAULT 0 CHECK (failures >= 0),
    next_number integer NOT NULL DEFAULT 1 CHECK (next_number > 0),
    not_before date NOT NULL,
    etag integer NOT NULL DEFAULT 1,
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    CHECK (amount <= amount_limit),
    CHECK (end_date IS NULL OR count IS NULL),
    CHECK (end_date >= start_date),
    CHECK (month_day IS NULL OR frequency = 'monthly')
);
SELECT kit.keep('transfer.schedule', 'state');
CREATE INDEX schedule_party ON transfer.schedule (party_id, id);
CREATE INDEX schedule_active ON transfer.schedule (id) WHERE state = 'active';
CREATE INDEX schedule_ending ON transfer.schedule (id)
    WHERE state IN ('cancelled', 'finished') AND NOT mandate_ended;
CREATE INDEX schedule_waiting ON transfer.schedule (id)
    WHERE NOT mandate_active AND state IN ('active', 'paused');

-- Every approval that a schedule ever rested on: none is used twice.
CREATE TABLE transfer.schedule_approval (
    cause_id uuid NOT NULL,
    approval_id text PRIMARY KEY,
    schedule_id text NOT NULL REFERENCES transfer.schedule (id)
);
SELECT kit.keep('transfer.schedule_approval', 'history');

-- The due date of a run by its number. A day that a month does not have is its last day, and
-- each date is counted from the first one, so that later months keep their day.
CREATE FUNCTION transfer.occurrence(p_frequency text, p_start date, p_day integer, p_n integer)
RETURNS date LANGUAGE plpgsql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    month_start date;
    wanted integer;
    in_month integer;
    shift integer := 0;
BEGIN
    IF p_n < 1 OR p_n > 100000 THEN
        RETURN NULL;
    END IF;
    IF p_frequency = 'once' THEN
        RETURN CASE WHEN p_n = 1 THEN p_start END;
    ELSIF p_frequency = 'daily' THEN
        RETURN p_start + (p_n - 1);
    ELSIF p_frequency = 'weekly' THEN
        RETURN p_start + 7 * (p_n - 1);
    ELSIF p_frequency = 'yearly' THEN
        RETURN (p_start + make_interval(years => p_n - 1))::date;
    END IF;
    wanted := coalesce(p_day, extract(day FROM p_start)::integer);
    month_start := date_trunc('month', p_start::timestamp)::date;
    in_month := extract(day FROM (month_start + interval '1 month' - interval '1 day'))::integer;
    IF month_start + (least(wanted, in_month) - 1) < p_start THEN
        shift := 1;
    END IF;
    month_start := (month_start + make_interval(months => p_n - 1 + shift))::date;
    in_month := extract(day FROM (month_start + interval '1 month' - interval '1 day'))::integer;
    RETURN month_start + (least(wanted, in_month) - 1);
END;
$$;

-- The due date of a number of this schedule; nothing past its end.
CREATE FUNCTION transfer.due(s transfer.schedule, p_n integer) RETURNS date
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE WHEN (s.count IS NULL OR p_n <= s.count)
        AND (s.end_date IS NULL
            OR transfer.occurrence(s.frequency, s.start_date, s.month_day, p_n) <= s.end_date)
        THEN transfer.occurrence(s.frequency, s.start_date, s.month_day, p_n) END
$$;

-- The run date of a due date: moved off the closed days as chosen (TRF-043).
CREATE FUNCTION transfer.moved(p_due date, p_rule text, p_closed date[]) RETURNS date
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT CASE WHEN p_rule = 'same_day' THEN p_due ELSE
        (SELECT p_due + k * CASE WHEN p_rule = 'before' THEN -1 ELSE 1 END
        FROM generate_series(0, 30) AS k
        WHERE NOT (p_due + k * CASE WHEN p_rule = 'before' THEN -1 ELSE 1 END = ANY (p_closed))
        ORDER BY k LIMIT 1) END
$$;

CREATE FUNCTION transfer.guard_schedule() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    new_terms boolean;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'active' OR NEW.mandate_id IS NOT NULL OR NEW.mandate_active
            OR NEW.mandate_ended OR NEW.failures <> 0 OR NEW.next_number <> 1 THEN
            RAISE EXCEPTION 'a schedule begins without a mandate' USING ERRCODE = 'WC003';
        END IF;
        NEW.created_at := transaction_timestamp();
    ELSE
        IF (NEW.id, NEW.party_id, NEW.source_wallet_id, NEW.currency, NEW.frequency,
            NEW.start_date, NEW.month_day, NEW.end_date, NEW.count, NEW.day_rule, NEW.created_at)
            IS DISTINCT FROM (OLD.id, OLD.party_id, OLD.source_wallet_id, OLD.currency,
            OLD.frequency, OLD.start_date, OLD.month_day, OLD.end_date, OLD.count, OLD.day_rule,
            OLD.created_at) OR NEW.next_number < OLD.next_number OR NEW.etag < OLD.etag THEN
            RAISE EXCEPTION 'this schedule does not change so' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('active', 'paused'),
            ('paused', 'active'), ('active', 'cancelled'), ('paused', 'cancelled'),
            ('active', 'finished')) THEN
            RAISE EXCEPTION 'not a step of a schedule' USING ERRCODE = 'WC003';
        END IF;
        new_terms := (NEW.payee_id, NEW.target_ref, NEW.amount, NEW.amount_limit,
            NEW.approval_id) IS DISTINCT FROM (OLD.payee_id, OLD.target_ref, OLD.amount,
            OLD.amount_limit, OLD.approval_id)
            OR (OLD.mandate_id IS NOT NULL AND NEW.mandate_id IS DISTINCT FROM OLD.mandate_id);
        IF NOT new_terms THEN
            IF NEW.mandate_ended AND NEW.state NOT IN ('cancelled', 'finished') THEN
                RAISE EXCEPTION 'the schedule has not ended' USING ERRCODE = 'WC003';
            END IF;
            RETURN NEW;
        END IF;
        IF OLD.state NOT IN ('active', 'paused') OR NEW.approval_id = OLD.approval_id
            OR NEW.mandate_id IS NOT DISTINCT FROM OLD.mandate_id OR NEW.mandate_id IS NULL THEN
            RAISE EXCEPTION 'new terms need a new approval and mandate' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM transfer.payee p WHERE p.id = NEW.payee_id
        AND p.owner_party_id = NEW.party_id AND p.state IN ('new', 'confirmed')
        AND NEW.target_ref = CASE WHEN p.kind IN ('customer', 'wallet') THEN p.target_wallet_id
            WHEN p.kind IN ('bank_account', 'alias') THEN p.external_ref END) THEN
        RAISE EXCEPTION 'the payee is not usable' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON transfer.schedule
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_schedule();

CREATE FUNCTION transfer.note_approval() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' OR NEW.approval_id <> OLD.approval_id THEN
        INSERT INTO transfer.schedule_approval (approval_id, schedule_id)
        VALUES (NEW.approval_id, NEW.id);
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER note AFTER INSERT OR UPDATE ON transfer.schedule
    FOR EACH ROW EXECUTE FUNCTION transfer.note_approval();

-- §3.3. A row is one due date; the terms of the attempt in hand stand with it.
CREATE TABLE transfer.schedule_run (
    cause_id uuid NOT NULL,
    schedule_id text NOT NULL REFERENCES transfer.schedule (id),
    number integer NOT NULL CHECK (number > 0),
    due_date date NOT NULL,
    run_date date NOT NULL,
    state text NOT NULL
        CHECK (state IN ('due', 'submitted', 'waiting_retry', 'done', 'failed', 'skipped')),
    attempt integer NOT NULL DEFAULT 0 CHECK (attempt >= 0),
    attempted_minute integer,
    claimed_until timestamptz,
    payee_id text,
    amount bigint,
    mandate_id text,
    source_wallet_id text,
    target_ref text,
    movement_type text
        CHECK (movement_type IN ('p2p_transfer', 'bank_transfer_out', 'instant_out')),
    quote_id text UNIQUE CHECK (quote_id ~ '^qte_[0-9a-z]{26}$'),
    movement_id text UNIQUE CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    reason text CHECK (reason ~ '^[a-z_]{1,40}$'),
    PRIMARY KEY (schedule_id, number),
    UNIQUE (schedule_id, due_date),
    CHECK (state <> 'done' OR movement_id IS NOT NULL),
    CHECK ((attempt = 0) = (movement_type IS NULL)),
    CHECK ((target_ref LIKE 'wal%') = (movement_type = 'p2p_transfer'))
);
SELECT kit.keep('transfer.schedule_run', 'state');
CREATE INDEX run_open ON transfer.schedule_run (schedule_id)
    WHERE state IN ('due', 'submitted', 'waiting_retry');

CREATE FUNCTION transfer.guard_run() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    s transfer.schedule;
BEGIN
    IF TG_OP = 'INSERT' THEN
        SELECT * INTO s FROM transfer.schedule WHERE id = NEW.schedule_id FOR UPDATE;
        IF NEW.state NOT IN ('due', 'skipped') OR NEW.attempt <> 0 OR NEW.quote_id IS NOT NULL
            OR NEW.movement_type IS NOT NULL OR NEW.movement_id IS NOT NULL OR NEW.number <> s.next_number
            OR NEW.due_date IS DISTINCT FROM transfer.due(s, NEW.number)
            OR (NEW.state = 'due' AND (s.state <> 'active' OR NOT s.mandate_active)) THEN
            RAISE EXCEPTION 'not the next run of a schedule' USING ERRCODE = 'WC003';
        END IF;
        UPDATE transfer.schedule SET next_number = NEW.number + 1 WHERE id = s.id;
        RETURN NEW;
    END IF;
    IF (NEW.schedule_id, NEW.number, NEW.due_date, NEW.run_date)
        IS DISTINCT FROM (OLD.schedule_id, OLD.number, OLD.due_date, OLD.run_date)
        OR (OLD.state IN ('done', 'failed', 'skipped') AND NEW IS DISTINCT FROM OLD) THEN
        RAISE EXCEPTION 'this run does not change so' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'submitted' AND OLD.state IN ('due', 'waiting_retry') THEN
        SELECT * INTO s FROM transfer.schedule WHERE id = NEW.schedule_id FOR UPDATE;
        IF s.state <> 'active' OR NOT s.mandate_active THEN
            RAISE EXCEPTION 'the schedule does not run' USING ERRCODE = 'WC003';
        END IF;
        NEW.attempt := OLD.attempt + 1;
        NEW.payee_id := s.payee_id;
        NEW.amount := s.amount;
        NEW.mandate_id := s.mandate_id;
        NEW.source_wallet_id := s.source_wallet_id;
        NEW.target_ref := s.target_ref;
        NEW.quote_id := NULL;
        NEW.movement_id := NULL;
        RETURN NEW;
    END IF;
    IF (NEW.attempt, NEW.attempted_minute, NEW.payee_id, NEW.amount, NEW.mandate_id,
        NEW.source_wallet_id, NEW.target_ref, NEW.movement_type)
        IS DISTINCT FROM (OLD.attempt, OLD.attempted_minute, OLD.payee_id, OLD.amount,
        OLD.mandate_id, OLD.source_wallet_id, OLD.target_ref, OLD.movement_type)
        OR (OLD.quote_id IS NOT NULL AND NEW.quote_id IS DISTINCT FROM OLD.quote_id)
        OR (OLD.movement_id IS NOT NULL AND NEW.movement_id IS DISTINCT FROM OLD.movement_id)
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('due', 'skipped'),
            ('submitted', 'done'), ('submitted', 'waiting_retry'), ('submitted', 'failed'),
            ('waiting_retry', 'failed'))) THEN
        RAISE EXCEPTION 'not a step of a run' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON transfer.schedule_run
    FOR EACH ROW EXECUTE FUNCTION transfer.guard_run();

-- Stores a new schedule once. 'known' is the same one again; 'approval' a used approval.
CREATE FUNCTION transfer.add_schedule(p jsonb) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    n transfer.schedule := jsonb_populate_record(NULL::transfer.schedule, p);
    held transfer.schedule;
BEGIN
    PERFORM pg_advisory_xact_lock(7521, hashtext(n.id));
    SELECT * INTO held FROM transfer.schedule WHERE id = n.id;
    IF FOUND THEN
        -- The same one again, or nothing: a receiver that moved must be approved anew.
        RETURN CASE WHEN (held.party_id, held.approval_id, held.target_ref)
            = (n.party_id, n.approval_id, n.target_ref) THEN 'known' ELSE 'approval' END;
    END IF;
    PERFORM pg_advisory_xact_lock(7522, hashtext(n.approval_id));
    IF EXISTS (SELECT 1 FROM transfer.schedule_approval a WHERE a.approval_id = n.approval_id) THEN
        RETURN 'approval';
    END IF;
    INSERT INTO transfer.schedule (id, party_id, source_wallet_id, payee_id, target_ref,
        amount, amount_limit, currency, frequency, start_date, month_day, end_date, count,
        day_rule, approval_id, not_before)
    VALUES (n.id, n.party_id, n.source_wallet_id, n.payee_id, n.target_ref, n.amount,
        n.amount_limit, n.currency, n.frequency, n.start_date, n.month_day, n.end_date, n.count,
        n.day_rule, n.approval_id, n.not_before);
    RETURN 'stored';
END;
$$;

-- Pause, resume or cancel by a person, under the lock of the schedule. A cancel stops every
-- run that is not submitted and says whether one is.
CREATE FUNCTION transfer.set_schedule(p_id text, p_party text, p_state text, p_reason text,
    p_not_before date)
RETURNS jsonb LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    s transfer.schedule;
BEGIN
    SELECT * INTO s FROM transfer.schedule
    WHERE id = p_id AND (p_party IS NULL OR party_id = p_party) AND mandate_id IS NOT NULL
    FOR UPDATE;
    IF NOT FOUND THEN
        RETURN jsonb_build_object('found', false);
    END IF;
    IF p_state = 'cancelled' AND s.state IN ('active', 'paused') THEN
        UPDATE transfer.schedule SET state = 'cancelled', pause_reason = NULL, etag = etag + 1
        WHERE id = p_id;
        UPDATE transfer.schedule_run SET state = 'skipped', reason = 'cancelled'
        WHERE schedule_id = p_id AND state = 'due';
        UPDATE transfer.schedule_run SET state = 'failed', reason = 'cancelled'
        WHERE schedule_id = p_id AND state = 'waiting_retry';
    ELSIF p_state = 'paused' AND s.state = 'active' THEN
        UPDATE transfer.schedule SET state = 'paused', pause_reason = p_reason, etag = etag + 1
        WHERE id = p_id;
        UPDATE transfer.schedule_run SET state = 'skipped', reason = 'paused'
        WHERE schedule_id = p_id AND state = 'due';
        UPDATE transfer.schedule_run SET state = 'failed', reason = 'paused'
        WHERE schedule_id = p_id AND state = 'waiting_retry';
    ELSIF p_state = 'active' AND s.state = 'paused' THEN
        -- Dates that passed while paused are not made up.
        UPDATE transfer.schedule SET state = 'active', pause_reason = NULL, failures = 0,
            not_before = greatest(not_before, p_not_before), etag = etag + 1
        WHERE id = p_id;
    ELSIF s.state <> p_state THEN
        RETURN jsonb_build_object('found', true, 'allowed', false);
    END IF;
    RETURN jsonb_build_object('found', true, 'allowed', true, 'submitted', EXISTS (
        SELECT 1 FROM transfer.schedule_run r WHERE r.schedule_id = p_id AND r.state = 'submitted'));
END;
$$;

-- Makes the runs whose run date is reached. A date that passed is never made up: it is
-- skipped, and told unless the schedule was paused then.
CREATE FUNCTION transfer.open_runs(p_today date, p_minute integer, p_run_minute integer,
    p_closed date[], p_page integer)
RETURNS jsonb LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    s transfer.schedule;
    n integer;
    d date;
    r date;
    missed jsonb := '[]';
BEGIN
    FOR s IN SELECT * FROM transfer.schedule x
        WHERE x.state = 'active' AND x.mandate_active
            AND transfer.moved(transfer.due(x, x.next_number), x.day_rule, p_closed) <= p_today
        ORDER BY x.id LIMIT p_page FOR UPDATE SKIP LOCKED
    LOOP
        n := s.next_number;
        FOR step IN 1..400 LOOP
            d := transfer.due(s, n);
            EXIT WHEN d IS NULL;
            r := transfer.moved(d, s.day_rule, p_closed);
            EXIT WHEN r IS NULL OR r > p_today OR (r = p_today AND p_minute < p_run_minute);
            INSERT INTO transfer.schedule_run (schedule_id, number, due_date, run_date, state,
                reason)
            VALUES (s.id, n, d, r,
                CASE WHEN r < p_today OR r < s.not_before THEN 'skipped' ELSE 'due' END,
                CASE WHEN r < s.not_before THEN 'paused' WHEN r < p_today THEN 'missed' END);
            IF r < p_today AND r >= s.not_before THEN
                missed := missed || jsonb_build_object('schedule', s.id, 'due', d,
                    'amount', s.amount, 'currency', s.currency);
            END IF;
            n := n + 1;
        END LOOP;
    END LOOP;
    RETURN missed;
END;
$$;

-- Takes runs that have work now, each for one task until its time has passed.
CREATE FUNCTION transfer.claim_runs(p_today date, p_minute integer, p_retries integer[],
    p_lease integer, p_page integer)
RETURNS jsonb LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    WITH taken AS (
        SELECT schedule_id, number FROM transfer.schedule_run
        WHERE state IN ('due', 'submitted', 'waiting_retry')
            AND (claimed_until IS NULL OR claimed_until < clock_timestamp())
            AND (state <> 'waiting_retry' OR run_date < p_today OR EXISTS (
                SELECT 1 FROM unnest(p_retries) AS m
                WHERE m > attempted_minute AND m <= p_minute))
        ORDER BY claimed_until NULLS FIRST, schedule_id, number
        LIMIT p_page FOR UPDATE SKIP LOCKED
    ), held AS (
        UPDATE transfer.schedule_run r
        SET claimed_until = clock_timestamp() + make_interval(secs => p_lease)
        FROM taken t WHERE r.schedule_id = t.schedule_id AND r.number = t.number
        RETURNING r.schedule_id, r.number
    )
    SELECT coalesce(jsonb_agg(jsonb_build_array(schedule_id, number)), '[]') FROM held
$$;

-- The end of a run or of one attempt, with the count of failures (TRF-047, TRF-048). A
-- `p_pause` pauses at once.
CREATE FUNCTION transfer.end_run(p_id text, p_number integer, p_state text, p_reason text,
    p_movement text, p_pause_after integer, p_pause text)
RETURNS jsonb LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    s transfer.schedule;
    r transfer.schedule_run;
    paused boolean := false;
BEGIN
    SELECT * INTO s FROM transfer.schedule WHERE id = p_id FOR UPDATE;
    SELECT * INTO r FROM transfer.schedule_run WHERE schedule_id = p_id AND number = p_number
        FOR UPDATE;
    IF r.state IS NULL OR r.state IN ('done', 'failed', 'skipped')
        OR (r.state = 'due' AND p_state <> 'skipped') THEN
        RETURN jsonb_build_object('changed', false);
    END IF;
    UPDATE transfer.schedule_run SET state = p_state, reason = p_reason,
        movement_id = coalesce(movement_id, p_movement), claimed_until = NULL
    WHERE schedule_id = p_id AND number = p_number;
    IF p_state = 'done' THEN
        UPDATE transfer.schedule SET failures = 0 WHERE id = p_id;
    ELSIF p_state = 'failed' AND p_reason NOT IN ('cancelled', 'paused') THEN
        paused := s.state = 'active'
            AND (p_pause IS NOT NULL OR s.failures + 1 >= p_pause_after);
        UPDATE transfer.schedule SET failures = failures + 1,
            state = CASE WHEN paused THEN 'paused' ELSE state END,
            pause_reason = CASE WHEN paused THEN coalesce(p_pause, 'failures')
                ELSE pause_reason END,
            etag = etag + CASE WHEN paused THEN 1 ELSE 0 END
        WHERE id = p_id;
    END IF;
    RETURN jsonb_build_object('changed', true, 'paused', paused, 'due', r.due_date,
        'amount', coalesce(r.amount, s.amount), 'currency', s.currency);
END;
$$;

-- A schedule without a further date and without a run in hand is finished.
CREATE FUNCTION transfer.finish_schedules(p_page integer) RETURNS integer
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    WITH done AS (
        UPDATE transfer.schedule SET state = 'finished', etag = etag + 1
        WHERE id IN (SELECT x.id FROM transfer.schedule x
            WHERE x.state = 'active' AND transfer.due(x, x.next_number) IS NULL
                AND NOT EXISTS (SELECT 1 FROM transfer.schedule_run r WHERE r.schedule_id = x.id
                    AND r.state IN ('due', 'submitted', 'waiting_retry'))
            ORDER BY x.id LIMIT p_page FOR UPDATE SKIP LOCKED)
        RETURNING 1
    )
    SELECT count(*)::integer FROM done
$$;

REVOKE EXECUTE ON FUNCTION transfer.add_schedule(jsonb),
    transfer.set_schedule(text, text, text, text, date),
    transfer.open_runs(date, integer, integer, date[], integer),
    transfer.claim_runs(date, integer, integer[], integer, integer),
    transfer.end_run(text, integer, text, text, text, integer, text),
    transfer.finish_schedules(integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION transfer.add_schedule(jsonb),
    transfer.set_schedule(text, text, text, text, date),
    transfer.open_runs(date, integer, integer, date[], integer),
    transfer.claim_runs(date, integer, integer[], integer, integer),
    transfer.end_run(text, integer, text, text, text, integer, text),
    transfer.finish_schedules(integer),
    transfer.occurrence(text, date, integer, integer),
    transfer.due(transfer.schedule, integer),
    transfer.moved(date, text, date[]) TO transfer_write;
GRANT EXECUTE ON FUNCTION transfer.occurrence(text, date, integer, integer),
    transfer.due(transfer.schedule, integer), transfer.moved(date, text, date[]) TO transfer_read;
