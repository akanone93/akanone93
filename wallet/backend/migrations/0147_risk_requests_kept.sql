-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Requests for information (RSK-096) and amounts kept at a receiver (RSK-098, RSK-099).
ALTER TABLE risk.completed ADD COLUMN completed_at timestamptz;
ALTER TABLE risk.completed ADD COLUMN currency text;

-- The deadline stands still while a case waits, for a bounded time in total. It is moved
-- here and nowhere else.
ALTER TABLE risk.case_file ADD COLUMN paused_at timestamptz;
ALTER TABLE risk.case_file ADD COLUMN info_until timestamptz;
ALTER TABLE risk.case_file ADD COLUMN info_allowance integer NOT NULL DEFAULT 0
    CHECK (info_allowance BETWEEN 0 AND 2592000);
ALTER TABLE risk.case_file ADD COLUMN info_extension interval NOT NULL DEFAULT '0';
ALTER TABLE risk.case_file ADD COLUMN paused_total interval NOT NULL DEFAULT '0';

CREATE FUNCTION risk.pause_case() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    used interval;
BEGIN
    IF TG_OP = 'INSERT' THEN
        NEW.paused_at := NULL;
        NEW.paused_total := '0';
        NEW.info_extension := '0';
        NEW.info_allowance := 0;
        RETURN NEW;
    END IF;
    IF (NEW.due_at, NEW.paused_at, NEW.paused_total, NEW.info_extension)
            IS DISTINCT FROM
            (OLD.due_at, OLD.paused_at, OLD.paused_total, OLD.info_extension)
        OR OLD.info_allowance <> 0 AND NEW.info_allowance <> OLD.info_allowance THEN
        RAISE EXCEPTION 'a deadline is not moved' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'waiting' AND OLD.state <> 'waiting' THEN
        NEW.info_extension := greatest(interval '0', least(
            NEW.info_until - transaction_timestamp(),
            NEW.info_allowance * interval '1 second' - OLD.paused_total));
        NEW.paused_at := transaction_timestamp();
        NEW.due_at := OLD.due_at + coalesce(NEW.info_extension, interval '0');
    ELSIF OLD.state = 'waiting' AND NEW.state <> 'waiting' THEN
        used := least(transaction_timestamp() - OLD.paused_at, OLD.info_extension);
        NEW.due_at := OLD.due_at - (OLD.info_extension - used);
        NEW.paused_total := OLD.paused_total + used;
        NEW.paused_at := NULL;
        NEW.info_extension := '0';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER pause BEFORE INSERT OR UPDATE ON risk.case_file
    FOR EACH ROW EXECUTE FUNCTION risk.pause_case();

CREATE TABLE risk.information_request (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    case_id uuid NOT NULL REFERENCES risk.case_file (id),
    party text NOT NULL CHECK (party LIKE 'pty\_%'),
    movement text,
    asked text[] NOT NULL CHECK (cardinality(asked) BETWEEN 1 AND 6),
    answer_by timestamptz NOT NULL,
    state text NOT NULL DEFAULT 'asked' CHECK (state IN ('asked', 'answered', 'closed')),
    asked_by text NOT NULL CHECK (asked_by LIKE 'stf\_%')
);
CREATE UNIQUE INDEX request_open ON risk.information_request (case_id) WHERE state = 'asked';
CREATE INDEX request_due ON risk.information_request (answer_by) WHERE state = 'asked';
SELECT kit.keep('risk.information_request', 'state');

CREATE FUNCTION risk.guard_request() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'asked' OR NOT EXISTS (SELECT 1 FROM risk.case_file AS c
            WHERE c.id = NEW.case_id AND c.state <> 'decided'
                AND c.kind NOT IN ('aml', 'insider') AND NEW.party = ANY(c.parties)) THEN
            RAISE EXCEPTION 'only a party of an open case is asked' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.state <> 'asked'
        OR (NEW.id, NEW.case_id, NEW.party, NEW.movement, NEW.asked, NEW.answer_by)
            IS DISTINCT FROM
            (OLD.id, OLD.case_id, OLD.party, OLD.movement, OLD.asked, OLD.answer_by)
        OR NEW.state = 'answered' AND OLD.answer_by <= transaction_timestamp() THEN
        RAISE EXCEPTION 'a request that has ended stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON risk.information_request
    FOR EACH ROW EXECUTE FUNCTION risk.guard_request();

CREATE TABLE risk.kept (
    cause_id uuid NOT NULL,
    movement text PRIMARY KEY,
    restriction uuid NOT NULL UNIQUE,
    report text NOT NULL,
    reporter text NOT NULL,
    wallet text NOT NULL,
    amount bigint NOT NULL CHECK (amount > 0),
    currency text NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    ends_at timestamptz NOT NULL,
    state text NOT NULL DEFAULT 'placing' CHECK (state IN ('placing', 'kept', 'free')),
    free_due boolean NOT NULL DEFAULT false
);
CREATE INDEX kept_reporter ON risk.kept (reporter, at);
CREATE INDEX kept_report ON risk.kept (report);
CREATE INDEX kept_due ON risk.kept (ends_at) WHERE state <> 'free';
CREATE INDEX kept_free ON risk.kept (restriction) WHERE free_due AND state <> 'free';
SELECT kit.keep('risk.kept', 'state');

-- Every prolongation, only ever added: the new end, the case, the reason and the two persons.
CREATE TABLE risk.prolongation (
    cause_id uuid NOT NULL,
    movement text NOT NULL REFERENCES risk.kept (movement),
    ends_at timestamptz NOT NULL,
    case_id uuid NOT NULL REFERENCES risk.case_file (id),
    reason text NOT NULL CHECK (reason <> ''),
    first_staff text NOT NULL CHECK (first_staff LIKE 'stf\_%'),
    second_staff text NOT NULL CHECK (second_staff LIKE 'stf\_%'),
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    PRIMARY KEY (movement, ends_at),
    CONSTRAINT prolongation_two CHECK (first_staff <> second_staff)
);
SELECT kit.keep('risk.prolongation', 'history');

-- Two persons who are not concerned prolong an amount that is still kept, with the case of
-- its report that is open or confirmed (RSK-099).
CREATE FUNCTION risk.guard_prolongation() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held risk.kept;
    holder text;
BEGIN
    SELECT k.* INTO held FROM risk.kept AS k WHERE k.movement = NEW.movement FOR UPDATE;
    IF held.state IS DISTINCT FROM 'kept' OR held.free_due
        OR held.ends_at <= transaction_timestamp() OR NEW.ends_at <= held.ends_at
        OR NEW.ends_at > transaction_timestamp() + interval '72 hours' THEN
        RAISE EXCEPTION 'only a kept amount is prolonged, before its end' USING ERRCODE = 'WC003';
    END IF;
    SELECT m.destination INTO holder FROM risk.completed AS m WHERE m.movement = NEW.movement;
    IF holder IS NULL
        OR risk.conflicted(NEW.first_staff, ARRAY[held.reporter, holder])
        OR risk.conflicted(NEW.second_staff, ARRAY[held.reporter, holder]) THEN
        RAISE EXCEPTION 'a person concerned does not prolong' USING ERRCODE = 'WC003';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM risk.case_file AS c WHERE c.id = NEW.case_id
        AND c.kind = 'customer_report' AND c.subject = held.report
        AND (c.state <> 'decided' OR c.result = 'confirmed')) THEN
        RAISE EXCEPTION 'only the case of this report prolongs' USING ERRCODE = 'WC003';
    END IF;
    NEW.at := transaction_timestamp();
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT ON risk.prolongation
    FOR EACH ROW EXECUTE FUNCTION risk.guard_prolongation();

-- 72 h is the most that trust.keepTime may be.
CREATE FUNCTION risk.guard_kept() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.ends_at > transaction_timestamp() + interval '72 hours'
        AND (TG_OP = 'INSERT' OR NEW.ends_at IS DISTINCT FROM OLD.ends_at) THEN
        RAISE EXCEPTION 'an amount is kept for a limited time' USING ERRCODE = 'WC003';
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'placing' OR NOT EXISTS (
            SELECT 1 FROM risk.completed AS m WHERE m.movement = NEW.movement
                AND m.amount >= NEW.amount AND m.source = NEW.reporter) THEN
            RAISE EXCEPTION 'no more is kept than was paid' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.state = 'free'
        OR OLD.free_due AND NOT NEW.free_due
        OR NEW.amount > OLD.amount
        OR (NEW.movement, NEW.restriction, NEW.report, NEW.reporter, NEW.wallet,
                NEW.currency, NEW.at)
            IS DISTINCT FROM
            (OLD.movement, OLD.restriction, OLD.report, OLD.reporter, OLD.wallet,
                OLD.currency, OLD.at) THEN
        RAISE EXCEPTION 'a freed amount stays free' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND (NEW.state = 'placing' OR NEW.state = 'kept'
        AND (NEW.free_due OR NEW.ends_at <= transaction_timestamp())) THEN
        RAISE EXCEPTION 'an amount is not kept after its end' USING ERRCODE = 'WC003';
    END IF;
    -- The end grows only with the prolongation that this same transaction has added.
    IF NEW.ends_at > OLD.ends_at AND (OLD.state <> 'kept' OR OLD.free_due
        OR OLD.ends_at <= transaction_timestamp() OR NOT EXISTS (
            SELECT 1 FROM risk.prolongation AS p WHERE p.movement = NEW.movement
                AND p.ends_at = NEW.ends_at AND p.cause_id = kit.current_cause())) THEN
        RAISE EXCEPTION 'two persons prolong it with a case' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON risk.kept
    FOR EACH ROW EXECUTE FUNCTION risk.guard_kept();

-- A decided case ends its open request; a report of a customer that ends without
-- "confirmed" frees what was kept for it.
CREATE FUNCTION risk.end_of_case() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE risk.information_request SET state = 'closed', cause_id = NEW.cause_id
    WHERE case_id = NEW.id AND state = 'asked';
    IF NEW.kind = 'customer_report' AND NEW.result <> 'confirmed' THEN
        UPDATE risk.kept SET free_due = true, cause_id = NEW.cause_id
        WHERE report = NEW.subject AND state <> 'free';
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER ended AFTER UPDATE ON risk.case_file
    FOR EACH ROW WHEN (NEW.state = 'decided') EXECUTE FUNCTION risk.end_of_case();

-- A change with steps outside the database holds its key before its first effect, so that one
-- key never carries two contents, also in two calls at the same moment.
CREATE TABLE risk.started (
    cause_id uuid NOT NULL,
    caller text NOT NULL, operation text NOT NULL, key uuid NOT NULL,
    content bytea NOT NULL CHECK (octet_length(content) = 32),
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('risk.started', 'history');
REVOKE INSERT ON risk.started FROM risk_write;

CREATE FUNCTION risk.start_key(p_caller text, p_operation text, p_key uuid, p_content text)
RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    hash bytea := sha256(convert_to(p_content, 'UTF8'));
BEGIN
    PERFORM pg_advisory_xact_lock(7371, hashtext(p_caller || ' ' || p_operation || ' ' || p_key));
    INSERT INTO risk.started (caller, operation, key, content)
        VALUES (p_caller, p_operation, p_key, hash) ON CONFLICT DO NOTHING;
    RETURN EXISTS (SELECT 1 FROM risk.started AS s WHERE s.caller = p_caller
        AND s.operation = p_operation AND s.key = p_key AND s.content = hash);
END;
$$;
GRANT EXECUTE ON FUNCTION risk.start_key(text, text, uuid, text) TO risk_write;
