-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- MIG-038: savings and points are compared with the control sums of the old system.
ALTER TABLE migration.line ADD COLUMN sum_code text,
    ADD COLUMN sum_value bigint CHECK (sum_value >= 0);

CREATE TABLE migration.control (
    cause_id uuid NOT NULL,
    run_id uuid   NOT NULL REFERENCES migration.run,
    code   text   NOT NULL CHECK (code ~ '^(points|savings_[a-z]{3})$'),
    value  bigint NOT NULL CHECK (value >= 0),
    PRIMARY KEY (run_id, code)
);
SELECT kit.keep('migration.control', 'history');

CREATE FUNCTION migration.guard_control() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM migration.run AS r WHERE r.id = NEW.run_id AND r.state = 'prepared'
        AND r.generation = 0) THEN
        RAISE EXCEPTION 'a control sum is given at the start' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_control BEFORE INSERT ON migration.control
    FOR EACH ROW EXECUTE FUNCTION migration.guard_control();

CREATE FUNCTION migration.guard_line_sum() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.sum_code, NEW.sum_value) IS DISTINCT FROM (OLD.sum_code, OLD.sum_value) THEN
        RAISE EXCEPTION 'a line does not change' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_line_sum BEFORE UPDATE ON migration.line
    FOR EACH ROW EXECUTE FUNCTION migration.guard_line_sum();

-- With `p_created` the lines that have had their effect, else all that are not refused.
CREATE FUNCTION migration.sums_agree(p_run uuid, p_created boolean) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT NOT EXISTS (
        SELECT FROM (SELECT c.code, c.value FROM migration.control AS c WHERE c.run_id = p_run) AS o
        FULL JOIN (SELECT l.sum_code AS code, sum(l.sum_value) AS value
            FROM migration.line AS l JOIN migration.run AS u
                ON u.id = l.run_id AND u.generation = l.generation
            WHERE l.run_id = p_run AND l.sum_code IS NOT NULL
                AND CASE WHEN p_created THEN coalesce(l.result IN ('created', 'matched', 'skipped'), false)
                    ELSE l.result IS DISTINCT FROM 'rejected' END
            GROUP BY l.sum_code) AS f ON f.code = o.code
        WHERE coalesce(o.value, 0) <> coalesce(f.value, 0));
$$;

CREATE FUNCTION migration.guard_sums() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state <> OLD.state AND (NEW.state = 'trial' AND NOT migration.sums_agree(NEW.id, false)
        OR NEW.state IN ('compared', 'accepted') AND NOT migration.sums_agree(NEW.id, true)) THEN
        RAISE EXCEPTION 'savings or points differ' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_sums BEFORE UPDATE ON migration.run
    FOR EACH ROW EXECUTE FUNCTION migration.guard_sums();

GRANT EXECUTE ON FUNCTION migration.sums_agree(uuid, boolean) TO migration_write, migration_read;

-- What staff must look at, until the queue has taken it (at least once).
CREATE TABLE migration.exception (
    cause_id uuid NOT NULL,
    id         text    PRIMARY KEY CHECK (id ~ '^[a-z]:[0-9a-f-]{36}$'),
    run_id     uuid    NOT NULL REFERENCES migration.run,
    generation integer NOT NULL,
    reason     text    NOT NULL CHECK (reason ~ '^[a-z_]{1,40}$'),
    withdrawn  boolean NOT NULL,
    sent       boolean NOT NULL
);
CREATE INDEX exception_unsent ON migration.exception (id) WHERE NOT sent;
CREATE INDEX exception_run ON migration.exception (run_id) WHERE NOT withdrawn;
SELECT kit.keep('migration.exception', 'state');
