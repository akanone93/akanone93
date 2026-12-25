-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- MIG-051, MIG-053: pause, the lines that were handed to an owner, and the rollback.
ALTER TABLE migration.run ADD COLUMN rolling_back boolean NOT NULL DEFAULT false,
    ADD COLUMN started_at timestamptz;
CREATE INDEX run_rolling_back ON migration.run (id) WHERE rolling_back AND state <> 'rolled_back';
CREATE INDEX run_started ON migration.run (environment, started_at);
ALTER TABLE migration.line ADD COLUMN taken boolean NOT NULL DEFAULT false;
CREATE INDEX line_created ON migration.line (run_id, step, line) WHERE result = 'created';
ALTER TABLE migration.imported ADD COLUMN removed boolean NOT NULL DEFAULT false;
ALTER TABLE migration.opening ADD COLUMN reversed boolean NOT NULL DEFAULT false;
CREATE INDEX opening_run ON migration.opening (run_id);
DROP INDEX migration.imported_one_party;
CREATE UNIQUE INDEX imported_one_party ON migration.imported (environment, target)
    WHERE object_type IN ('person', 'organisation') AND NOT removed;
ALTER TABLE migration.history DROP CONSTRAINT history_pkey,
    ADD PRIMARY KEY (environment, key_hash, wallet_id);
ALTER TABLE migration.old_code DROP CONSTRAINT old_code_pkey,
    ADD PRIMARY KEY (environment, value_hash, run_id);

CREATE FUNCTION migration.guard_rollback() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'running' AND OLD.state <> 'running' AND OLD.started_at IS NULL THEN
        NEW.started_at := transaction_timestamp();
    END IF;
    IF NEW.rolling_back AND NOT OLD.rolling_back
        AND OLD.state NOT IN ('running', 'failed', 'compared') THEN
        RAISE EXCEPTION 'not to be rolled back' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.rolling_back AND NOT NEW.rolling_back AND (
        EXISTS (SELECT FROM migration.opening AS o WHERE o.run_id = OLD.id AND o.reversed)
        OR EXISTS (SELECT FROM migration.imported AS i WHERE i.run_id = OLD.id AND i.removed)) THEN
        RAISE EXCEPTION 'a rollback that began goes on' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND OLD.rolling_back
        AND NEW.state NOT IN ('running', 'failed', 'rolled_back') THEN
        RAISE EXCEPTION 'a run that is rolled back goes nowhere else' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state = 'rolled_back' AND OLD.state <> 'rolled_back' AND (NOT OLD.rolling_back
        OR EXISTS (SELECT FROM migration.opening AS o
            WHERE o.run_id = OLD.id AND o.posted AND NOT o.reversed)
        OR EXISTS (SELECT FROM migration.line AS l
            WHERE l.run_id = OLD.id AND l.generation = OLD.generation AND l.taken AND l.result IS NULL)) THEN
        RAISE EXCEPTION 'balances stand or lines are open' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_rollback BEFORE UPDATE ON migration.run
    FOR EACH ROW EXECUTE FUNCTION migration.guard_rollback();

CREATE FUNCTION migration.rolling_back(p_run uuid) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT r.rolling_back FROM migration.run AS r WHERE r.id = p_run;
$$;

CREATE OR REPLACE FUNCTION migration.guard_imported() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND NEW.removed AND NOT OLD.removed THEN
        IF NOT migration.rolling_back(OLD.run_id)
            OR (NEW.environment, NEW.object_type, NEW.key_hash, NEW.target, NEW.run_id, NEW.content_hash)
            IS DISTINCT FROM
            (OLD.environment, OLD.object_type, OLD.key_hash, OLD.target, OLD.run_id, OLD.content_hash) THEN
            RAISE EXCEPTION 'removed only by a rollback' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NOT EXISTS (SELECT FROM migration.run AS r WHERE r.id = NEW.run_id AND r.state = 'running'
        AND r.environment = NEW.environment AND (TG_OP = 'INSERT' OR r.updates OR OLD.removed))
        OR TG_OP = 'UPDATE' AND NOT OLD.removed AND (
            (NEW.environment, NEW.object_type, NEW.key_hash, NEW.target)
            IS DISTINCT FROM (OLD.environment, OLD.object_type, OLD.key_hash, OLD.target)
            OR OLD.object_type = 'opening_balance')
    THEN
        RAISE EXCEPTION 'taken over once; changed only by an approved update' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;

CREATE FUNCTION migration.guard_reversal() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.reversed IS DISTINCT FROM OLD.reversed
        AND (OLD.reversed OR NOT migration.rolling_back(OLD.run_id)) THEN
        RAISE EXCEPTION 'reversed only by a rollback' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_reversal BEFORE UPDATE ON migration.opening
    FOR EACH ROW EXECUTE FUNCTION migration.guard_reversal();

CREATE OR REPLACE FUNCTION migration.posted(p_run uuid, p_currency text) RETURNS bigint
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(sum(o.amount), 0)::bigint
    FROM migration.run AS u
    JOIN migration.line AS l ON l.run_id = u.id AND l.generation = u.generation
        AND l.object_type = 'opening_balance' AND l.result IN ('created', 'skipped')
    JOIN migration.opening AS o ON o.environment = u.environment AND o.wallet_id = l.target
    WHERE u.id = p_run AND o.posted AND NOT o.reversed AND o.currency = p_currency;
$$;

GRANT EXECUTE ON FUNCTION migration.rolling_back(uuid) TO migration_write;
