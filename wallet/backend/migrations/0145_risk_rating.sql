-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Rating, monitoring and reports of suspicion (RSK-070 to RSK-086).
ALTER TABLE risk.rating ADD COLUMN floor text
    CHECK (floor IN ('low', 'medium', 'high', 'prohibited'));
ALTER TABLE risk.rating ADD COLUMN raised_by text;
ALTER TABLE risk.rating ADD COLUMN first_staff text;
ALTER TABLE risk.rating ADD COLUMN second_staff text;
ALTER TABLE risk.rating ADD COLUMN lifted_at timestamptz;

CREATE FUNCTION risk.rank(p_rating text) RETURNS integer
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(array_position(ARRAY['low', 'medium', 'high', 'prohibited'], p_rating), 0);
$$;

-- No person lowers or accepts a rating alone, and never the one who raised it. A
-- calculation neither accepts, nor lifts "prohibited", nor passes below what staff set.
CREATE FUNCTION risk.guard_rating() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    lowered boolean := risk.rank(NEW.rating) < risk.rank(OLD.rating)
        OR risk.rank(NEW.floor) < risk.rank(OLD.floor);
    accepted boolean := OLD.state = 'awaiting_acceptance' AND NEW.state = 'current'
        AND NEW.rating <> 'prohibited';
BEGIN
    IF NEW.party <> OLD.party THEN
        RAISE EXCEPTION 'a rating stays with its party' USING ERRCODE = 'WC003';
    END IF;
    IF NOT lowered AND NOT accepted
        AND NEW.lifted_at IS NOT DISTINCT FROM OLD.lifted_at THEN
        RETURN NEW;
    END IF;
    IF NEW.set_by = 'staff' THEN
        IF NEW.first_staff IS NULL OR NEW.second_staff IS NULL
            OR NEW.first_staff = NEW.second_staff
            OR NEW.first_staff IS NOT DISTINCT FROM OLD.raised_by
            OR NEW.second_staff IS NOT DISTINCT FROM OLD.raised_by
            OR risk.conflicted(NEW.first_staff, ARRAY[NEW.party])
            OR risk.conflicted(NEW.second_staff, ARRAY[NEW.party]) THEN
            RAISE EXCEPTION 'two other persons decide this rating' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.set_by <> 'calculation' OR accepted OR OLD.state <> 'current'
        OR OLD.rating = 'prohibited' OR risk.rank(NEW.rating) < risk.rank(OLD.floor)
        OR NEW.floor IS DISTINCT FROM OLD.floor
        OR NEW.lifted_at IS DISTINCT FROM OLD.lifted_at THEN
        RAISE EXCEPTION 'a calculation does not do this' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON risk.rating
    FOR EACH ROW EXECUTE FUNCTION risk.guard_rating();

-- Parties whose rating is to be calculated again (RSK-072).
CREATE TABLE risk.rating_due (
    cause_id uuid NOT NULL,
    party text PRIMARY KEY,
    done boolean NOT NULL DEFAULT false
);
CREATE INDEX rating_due_open ON risk.rating_due (party) WHERE NOT done;
SELECT kit.keep('risk.rating_due', 'state');

ALTER TABLE risk.case_file ADD COLUMN decided_at timestamptz;
CREATE FUNCTION risk.note_decided() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'decided' THEN
        NEW.decided_at := transaction_timestamp();
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER noted BEFORE UPDATE ON risk.case_file
    FOR EACH ROW EXECUTE FUNCTION risk.note_decided();

-- Completed movements. A run claims them by the end of its period, each once (RSK-080).
CREATE TABLE risk.completed (
    cause_id uuid NOT NULL,
    movement text PRIMARY KEY,
    kind text NOT NULL,
    source text,
    destination text,
    amount bigint NOT NULL CHECK (amount >= 0),
    noted_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    hourly_at timestamptz,
    daily_at timestamptz
);
CREATE INDEX completed_hourly ON risk.completed (noted_at) WHERE hourly_at IS NULL;
CREATE INDEX completed_daily ON risk.completed (noted_at) WHERE daily_at IS NULL;
CREATE INDEX completed_hour ON risk.completed (hourly_at);
CREATE INDEX completed_day ON risk.completed (daily_at);
CREATE INDEX completed_pair ON risk.completed (source, destination);
SELECT kit.keep('risk.completed', 'state');

CREATE TABLE risk.monitor_run (
    cause_id uuid NOT NULL,
    grain text NOT NULL CHECK (grain IN ('hourly', 'daily')),
    period_end timestamptz NOT NULL,
    version bigint NOT NULL,
    examined bigint NOT NULL,
    done boolean NOT NULL,
    PRIMARY KEY (grain, period_end)
);
SELECT kit.keep('risk.monitor_run', 'state');

CREATE TABLE risk.alert (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    rule_id text NOT NULL,
    subject text NOT NULL,
    period_start timestamptz NOT NULL,
    period_end timestamptz NOT NULL,
    movements text[] NOT NULL CHECK (cardinality(movements) <= 500),
    movement_count bigint NOT NULL,
    case_id uuid NOT NULL REFERENCES risk.case_file (id),
    UNIQUE (rule_id, subject, period_start, period_end)
);
CREATE INDEX alert_case ON risk.alert (case_id);
SELECT kit.keep('risk.alert', 'state');

-- A report of suspicion, prepared with its case and approved by a second person.
CREATE TABLE risk.suspicion_report (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    case_id uuid NOT NULL UNIQUE REFERENCES risk.case_file (id),
    parties text[] NOT NULL,
    movements text[] NOT NULL,
    grounds text[] NOT NULL,
    note_ref text NOT NULL,
    prepared_by text NOT NULL,
    approved_by text CHECK (approved_by <> prepared_by),
    state text NOT NULL DEFAULT 'prepared'
        CHECK (state IN ('prepared', 'approved', 'dropped', 'handed_over')),
    created_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    due_at timestamptz NOT NULL,
    told_half boolean NOT NULL DEFAULT false,
    told_most boolean NOT NULL DEFAULT false,
    reporting_id text,
    CHECK (state NOT IN ('approved', 'handed_over') OR approved_by IS NOT NULL),
    CHECK (state <> 'handed_over' OR reporting_id IS NOT NULL)
);
CREATE INDEX suspicion_open ON risk.suspicion_report (created_at)
    WHERE state IN ('prepared', 'approved');
SELECT kit.keep('risk.suspicion_report', 'state');

CREATE FUNCTION risk.guard_suspicion() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'prepared' OR NEW.approved_by IS NOT NULL OR NOT EXISTS (
            SELECT 1 FROM risk.case_file AS c WHERE c.id = NEW.case_id
                AND c.state = 'decided' AND (c.kind, c.result) IN
                    (('aml', 'suspicion'), ('screening', 'match'))) THEN
            RAISE EXCEPTION 'a report begins prepared' USING ERRCODE = 'WC003';
        END IF;
        NEW.created_at := transaction_timestamp();
    ELSIF (NEW.id, NEW.case_id, NEW.parties, NEW.movements, NEW.grounds, NEW.note_ref,
            NEW.prepared_by, NEW.created_at, NEW.due_at)
        IS DISTINCT FROM (OLD.id, OLD.case_id, OLD.parties, OLD.movements, OLD.grounds,
            OLD.note_ref, OLD.prepared_by, OLD.created_at, OLD.due_at)
        OR NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN
            (('prepared', 'approved'), ('prepared', 'dropped'), ('approved', 'handed_over'))
        OR NEW.approved_by IS DISTINCT FROM OLD.approved_by AND (OLD.state <> 'prepared'
            OR risk.conflicted(NEW.approved_by, NEW.parties)) THEN
        RAISE EXCEPTION 'change of a report not allowed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON risk.suspicion_report
    FOR EACH ROW EXECUTE FUNCTION risk.guard_suspicion();

-- Parties to restrict after a suspicion; repeated until done (RSK-086).
CREATE TABLE risk.restrict_due (
    cause_id uuid NOT NULL,
    party text PRIMARY KEY,
    done boolean NOT NULL DEFAULT false
);
CREATE INDEX restrict_due_open ON risk.restrict_due (party) WHERE NOT done;
SELECT kit.keep('risk.restrict_due', 'state');

GRANT EXECUTE ON FUNCTION risk.rank(text) TO risk_write, risk_read;

-- Links between cases; a link changes neither case (RSK-097).
CREATE TABLE risk.case_link (
    cause_id uuid NOT NULL,
    case_id uuid NOT NULL REFERENCES risk.case_file (id),
    other_id uuid NOT NULL REFERENCES risk.case_file (id),
    relation text NOT NULL
        CHECK (relation IN ('same_person', 'same_payee', 'same_device', 'follows')),
    PRIMARY KEY (case_id, other_id, relation),
    CHECK (case_id <> other_id)
);
CREATE INDEX case_link_other ON risk.case_link (other_id);
SELECT kit.keep('risk.case_link', 'history');
