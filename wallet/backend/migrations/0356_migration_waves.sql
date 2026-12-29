-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- MIG-070..077: launch in waves. What opens, ends and resumes a wave stands here; the times
-- are those of the database, so that no other clock moves them.

-- One row: whether invitations are stopped for every wave.
CREATE TABLE migration.rollout (
    cause_id   uuid     NOT NULL,
    row_id     uuid     PRIMARY KEY CHECK (row_id = '00000000-0000-0000-0000-000000000000'),
    halted     boolean  NOT NULL DEFAULT false,
    alert_wave smallint,
    alert_code text,
    CHECK ((alert_wave IS NULL) = (alert_code IS NULL))
);
INSERT INTO migration.rollout (cause_id, row_id)
VALUES ('00000000-0000-0000-0000-000000000000', '00000000-0000-0000-0000-000000000000');
SELECT kit.keep('migration.rollout', 'state');

CREATE TABLE migration.wave (
    cause_id           uuid     NOT NULL,
    number             smallint PRIMARY KEY CHECK (number BETWEEN 1 AND 7),
    institution        text     NOT NULL,
    state              text     NOT NULL CHECK (state IN ('planned', 'open', 'stopped', 'done')),
    share_ppm          integer  NOT NULL,
    min_days           integer  NOT NULL,
    success_min_ppm    integer  NOT NULL CHECK (success_min_ppm BETWEEN 970000 AND 1000000),
    crash_max_ppm      integer  NOT NULL CHECK (crash_max_ppm BETWEEN 0 AND 10000),
    complaints_max_ppm integer  NOT NULL CHECK (complaints_max_ppm BETWEEN 0 AND 5000),
    support_max_ppm    integer  NOT NULL CHECK (support_max_ppm BETWEEN 0 AND 80000),
    since              timestamptz,
    opened_at          timestamptz,
    done_at            timestamptz,
    -- Waves 1 and 2 are named groups; the others a share of at most that of the table.
    CHECK (CASE WHEN number <= 2 THEN share_ppm = 0
        ELSE share_ppm BETWEEN 1 AND (ARRAY[10000, 50000, 200000, 500000, 1000000])[number - 2] END),
    -- At least the shortest times of the table, halved at most.
    CHECK (min_days >= (ARRAY[7, 7, 4, 4, 7, 7, 15])[number])
);
CREATE UNIQUE INDEX wave_one_running ON migration.wave ((true)) WHERE state IN ('open', 'stopped');
SELECT kit.keep('migration.wave', 'state');

CREATE TABLE migration.wave_decision (
    cause_id     uuid        NOT NULL,
    wave         smallint    NOT NULL CHECK (wave BETWEEN 1 AND 7),
    action       text        NOT NULL CHECK (action IN ('open', 'done', 'resume', 'stop')),
    by_staff     text        NOT NULL,
    second_staff text,
    role         text        NOT NULL,
    at           timestamptz NOT NULL DEFAULT transaction_timestamp(),
    CHECK (second_staff IS DISTINCT FROM by_staff),
    CHECK (action = 'stop' OR second_staff IS NOT NULL)
);
CREATE INDEX wave_decision_at ON migration.wave_decision (wave, action, at);
SELECT kit.keep('migration.wave_decision', 'history');

-- The checklist of the module document (§14); from_wave is the first wave that needs a point.
CREATE TABLE migration.launch_point (
    cause_id  uuid     NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    no        smallint PRIMARY KEY,
    point     text     NOT NULL UNIQUE,
    role      text     NOT NULL,
    from_wave smallint NOT NULL CHECK (from_wave BETWEEN 1 AND 7),
    UNIQUE (point, role)
);
INSERT INTO migration.launch_point (no, point, role, from_wave)
SELECT p.no, 'point_' || p.no, p.role,
    CASE WHEN p.no IN (38, 39, 44, 50) THEN 3 WHEN p.no IN (23, 25, 40) THEN 4
        WHEN p.no IN (30, 46) THEN 5 ELSE 1 END
FROM unnest(ARRAY[
    'compliance_officer', 'compliance_officer', 'compliance_officer', 'compliance_officer',
    'compliance_officer', 'finance_controller', 'finance_controller', 'finance_controller',
    'finance_operator', 'product_manager', 'finance_controller', 'finance_operator',
    'aml_officer', 'fraud_analyst', 'fraud_analyst', 'aml_officer', 'compliance_officer',
    'institution_admin', 'institution_admin', 'auditor', 'engineer', 'engineer', 'engineer',
    'engineer', 'engineer', 'engineer', 'finance_controller', 'finance_operator',
    'product_manager', 'product_manager', 'product_manager', 'product_manager',
    'finance_operator', 'support_lead', 'merchant_manager', 'card_operator', 'support_lead',
    'support_lead', 'agent_manager', 'merchant_manager', 'support_lead', 'support_lead',
    'marketing', 'compliance_officer', 'fraud_analyst', 'marketing', 'support_lead',
    'finance_controller', 'institution_admin', 'compliance_officer'
]) WITH ORDINALITY AS p (role, no);
SELECT kit.keep('migration.launch_point', 'history');
REVOKE INSERT ON migration.launch_point FROM migration_write;

CREATE TABLE migration.launch_signature (
    cause_id    uuid        NOT NULL,
    institution text        NOT NULL,
    point       text        NOT NULL,
    role        text        NOT NULL,
    proof_hash  text        NOT NULL CHECK (proof_hash ~ '^[0-9a-f]{64}$'),
    signed_by   text        NOT NULL,
    at          timestamptz NOT NULL DEFAULT transaction_timestamp(),
    PRIMARY KEY (institution, point, proof_hash),
    -- Only the responsible role of the point signs it.
    FOREIGN KEY (point, role) REFERENCES migration.launch_point (point, role)
);
SELECT kit.keep('migration.launch_signature', 'history');

-- The watched figures as they were read; a figure that is not known stays empty.
CREATE TABLE migration.reading (
    cause_id          uuid        NOT NULL,
    id                bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    taken_at          timestamptz NOT NULL,
    money_differences bigint      CHECK (money_differences >= 0),
    high_incidents    bigint      CHECK (high_incidents >= 0),
    success_ppm       integer     CHECK (success_ppm BETWEEN 0 AND 1000000),
    crash_ppm         integer     CHECK (crash_ppm >= 0),
    complaints_ppm    integer     CHECK (complaints_ppm >= 0),
    support_ppm       integer     CHECK (support_ppm >= 0)
);
SELECT kit.keep('migration.reading', 'history');

CREATE FUNCTION migration.stamp_reading() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    NEW.taken_at := transaction_timestamp();
    RETURN NEW;
END $$;
CREATE TRIGGER stamp_reading BEFORE INSERT ON migration.reading
    FOR EACH ROW EXECUTE FUNCTION migration.stamp_reading();

-- '' when every watched figure of the wave is known, fresh and within its limit; the code of
-- the figure that is past its limit; else 'unknown'.
CREATE FUNCTION migration.figure_fault(p_wave smallint) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce((
        SELECT CASE
            WHEN r.money_differences > 0 THEN 'money_difference'
            WHEN r.high_incidents > 0 THEN 'high_incident'
            WHEN r.success_ppm < w.success_min_ppm THEN 'success_rate'
            WHEN w.number >= 2 AND r.crash_ppm > w.crash_max_ppm THEN 'crash_rate'
            WHEN w.number >= 3 AND r.complaints_ppm > w.complaints_max_ppm THEN 'complaints'
            WHEN w.number >= 4 AND r.support_ppm > w.support_max_ppm THEN 'support_load'
            WHEN r.taken_at < transaction_timestamp() - interval '5 minutes'
                OR r.money_differences IS NULL OR r.high_incidents IS NULL OR r.success_ppm IS NULL
                OR (w.number >= 2 AND r.crash_ppm IS NULL)
                OR (w.number >= 3 AND r.complaints_ppm IS NULL)
                OR (w.number >= 4 AND r.support_ppm IS NULL) THEN 'unknown'
            ELSE '' END
        FROM migration.wave AS w,
            (SELECT * FROM migration.reading ORDER BY id DESC LIMIT 1) AS r
        WHERE w.number = p_wave), 'unknown')
$$;

-- Whether the next step of this wave may be taken: to open, to end, or to resume it.
CREATE FUNCTION migration.wave_ready(p_wave smallint) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce((
        SELECT migration.figure_fault(w.number) = '' AND CASE w.state
            WHEN 'planned' THEN NOT (SELECT o.halted FROM migration.rollout AS o)
                AND (w.number = 1 OR EXISTS (SELECT FROM migration.wave AS p
                    WHERE p.number = w.number - 1 AND p.state = 'done'))
                AND NOT EXISTS (SELECT FROM migration.launch_point AS l
                    WHERE l.from_wave <= w.number AND NOT EXISTS (
                        SELECT FROM migration.launch_signature AS s
                        WHERE s.institution = w.institution AND s.point = l.point))
            WHEN 'open' THEN NOT (SELECT o.halted FROM migration.rollout AS o)
                AND transaction_timestamp() >= w.since + make_interval(days => w.min_days)
            WHEN 'stopped' THEN true
            ELSE false END
        FROM migration.wave AS w WHERE w.number = p_wave), false)
$$;

CREATE FUNCTION migration.decided_twice(p_wave smallint, p_action text) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT FROM migration.wave_decision AS d WHERE d.wave = p_wave
        AND d.action = p_action AND d.at = transaction_timestamp() AND d.second_staff IS NOT NULL)
$$;

CREATE FUNCTION migration.guard_wave() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'planned' THEN
            RAISE EXCEPTION 'a wave begins planned' USING ERRCODE = 'WC003';
        END IF;
        NEW.since := NULL;
        NEW.opened_at := NULL;
        NEW.done_at := NULL;
        RETURN NEW;
    END IF;
    IF NEW.number <> OLD.number OR (OLD.state <> 'planned'
        AND (NEW.institution, NEW.share_ppm, NEW.min_days, NEW.success_min_ppm, NEW.crash_max_ppm,
            NEW.complaints_max_ppm, NEW.support_max_ppm) IS DISTINCT FROM
            (OLD.institution, OLD.share_ppm, OLD.min_days, OLD.success_min_ppm, OLD.crash_max_ppm,
            OLD.complaints_max_ppm, OLD.support_max_ppm)) THEN
        RAISE EXCEPTION 'the plan of an opened wave stays' USING ERRCODE = 'WC003';
    END IF;
    NEW.since := OLD.since;
    NEW.opened_at := OLD.opened_at;
    NEW.done_at := OLD.done_at;
    IF NEW.state = OLD.state THEN
        RETURN NEW;
    ELSIF OLD.state = 'open' AND NEW.state = 'stopped' THEN
        RETURN NEW;
    ELSIF OLD.state = 'planned' AND NEW.state = 'open'
        AND migration.wave_ready(OLD.number) AND migration.decided_twice(OLD.number, 'open') THEN
        NEW.since := transaction_timestamp();
        NEW.opened_at := transaction_timestamp();
    ELSIF OLD.state = 'open' AND NEW.state = 'done'
        AND migration.wave_ready(OLD.number) AND migration.decided_twice(OLD.number, 'done') THEN
        NEW.done_at := transaction_timestamp();
    ELSIF OLD.state = 'stopped' AND NEW.state = 'open'
        AND migration.wave_ready(OLD.number) AND migration.decided_twice(OLD.number, 'resume') THEN
        -- The shortest time is one of good operation: it counts anew.
        NEW.since := transaction_timestamp();
    ELSE
        RAISE EXCEPTION 'the wave is not ready' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_wave BEFORE INSERT OR UPDATE ON migration.wave
    FOR EACH ROW EXECUTE FUNCTION migration.guard_wave();

-- A stop is lifted only by two persons and while the figures of the last wave are good.
CREATE FUNCTION migration.guard_rollout() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.halted AND NOT NEW.halted AND (NOT EXISTS (SELECT FROM migration.wave_decision AS d
            WHERE d.action = 'resume' AND d.at = transaction_timestamp())
        OR coalesce((SELECT migration.figure_fault(w.number) FROM migration.wave AS w
            WHERE w.opened_at IS NOT NULL ORDER BY w.number DESC LIMIT 1), '') <> ''
        OR EXISTS (SELECT FROM migration.wave AS w WHERE w.state = 'stopped')) THEN
        RAISE EXCEPTION 'the stop is not to be lifted' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_rollout BEFORE UPDATE ON migration.rollout
    FOR EACH ROW EXECUTE FUNCTION migration.guard_rollout();

-- MIG-071: the region and the hash of a party are those of the first time it was seen.
CREATE TABLE migration.member (
    cause_id     uuid    NOT NULL,
    party_id     text    PRIMARY KEY,
    region       text    NOT NULL,
    slot         integer NOT NULL CHECK (slot BETWEEN 0 AND 999999),
    cohort       text    NOT NULL CHECK (cohort IN ('staff', 'friend', 'other')),
    invited_wave smallint,
    invited_at   timestamptz
);
CREATE INDEX member_waiting_slot ON migration.member (slot) WHERE invited_wave IS NULL;
CREATE INDEX member_waiting_cohort ON migration.member (cohort) WHERE invited_wave IS NULL;
SELECT kit.keep('migration.member', 'state');

-- Whether this party is let in now: no stop, good figures of the last opened wave, and a
-- place in a wave that was opened.
CREATE FUNCTION migration.may_switch(p_party text) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT NOT (SELECT o.halted FROM migration.rollout AS o)
        AND NOT EXISTS (SELECT FROM migration.wave AS w WHERE w.state = 'stopped')
        AND migration.figure_fault((SELECT w.number FROM migration.wave AS w
            WHERE w.state IN ('open', 'done') ORDER BY w.number DESC LIMIT 1)) = ''
        AND EXISTS (SELECT FROM migration.member AS m, migration.wave AS w
            WHERE m.party_id = p_party AND w.state IN ('open', 'done') AND (
                m.invited_wave IS NOT NULL
                OR (w.number = 1 AND m.cohort = 'staff')
                OR (w.number = 2 AND m.cohort IN ('staff', 'friend'))
                OR (w.number >= 3 AND m.slot < w.share_ppm)))
$$;

CREATE FUNCTION migration.guard_member() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND ((NEW.party_id, NEW.region, NEW.slot)
            IS DISTINCT FROM (OLD.party_id, OLD.region, OLD.slot)
        OR (OLD.invited_wave IS NOT NULL AND (NEW.invited_wave, NEW.invited_at)
            IS DISTINCT FROM (OLD.invited_wave, OLD.invited_at))) THEN
        RAISE EXCEPTION 'a place in the waves stays' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.invited_wave IS NOT NULL AND (TG_OP = 'INSERT' OR OLD.invited_wave IS NULL)
        AND NOT migration.may_switch(NEW.party_id) THEN
        RAISE EXCEPTION 'not to be invited' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_member BEFORE INSERT OR UPDATE ON migration.member
    FOR EACH ROW EXECUTE FUNCTION migration.guard_member();

-- MIG-075: one report a day in the time after the last wave.
CREATE TABLE migration.hypercare (
    cause_id          uuid    NOT NULL,
    day               date    PRIMARY KEY,
    success_ppm       integer,
    complaints_ppm    integer,
    money_differences bigint,
    support_ppm       integer,
    sent              boolean NOT NULL DEFAULT false
);
CREATE INDEX hypercare_unsent ON migration.hypercare (day) WHERE NOT sent;
SELECT kit.keep('migration.hypercare', 'state');

GRANT EXECUTE ON FUNCTION migration.figure_fault(smallint), migration.wave_ready(smallint),
    migration.decided_twice(smallint, text), migration.may_switch(text)
    TO migration_write, migration_read;
