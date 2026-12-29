-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- MIG-080..082: change of the wallet mode, full export and deletion on leaving.

CREATE TABLE migration.mode_change (
    cause_id     uuid NOT NULL,
    run_id       uuid PRIMARY KEY REFERENCES migration.run,
    attempt      uuid NOT NULL,
    first_staff  text NOT NULL,
    second_staff text NOT NULL,
    state        text NOT NULL CHECK (state IN ('comparing', 'agreed', 'in_effect')),
    CHECK (second_staff <> first_staff)
);
SELECT kit.keep('migration.mode_change', 'state');

-- One wallet and currency as each side holds it; a side that has none stays empty.
CREATE TABLE migration.mode_balance (
    cause_id     uuid   NOT NULL,
    run_id       uuid   NOT NULL REFERENCES migration.mode_change,
    attempt      uuid   NOT NULL,
    wallet       text   NOT NULL,
    currency     text   NOT NULL,
    before_minor bigint,
    after_minor  bigint,
    PRIMARY KEY (run_id, attempt, wallet, currency)
);
SELECT kit.keep('migration.mode_balance', 'state');

-- Something was compared, every wallet is the same on both sides, and each currency adds up
-- to the control total of the run.
CREATE FUNCTION migration.mode_agrees(p_run uuid, p_attempt uuid) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT FROM migration.mode_balance AS b
            WHERE b.run_id = p_run AND b.attempt = p_attempt)
        AND NOT EXISTS (SELECT FROM migration.mode_balance AS b
            WHERE b.run_id = p_run AND b.attempt = p_attempt
                AND b.before_minor IS DISTINCT FROM b.after_minor)
        AND NOT EXISTS (SELECT FROM
            (SELECT b.currency, sum(b.before_minor) AS held FROM migration.mode_balance AS b
                WHERE b.run_id = p_run AND b.attempt = p_attempt GROUP BY b.currency) AS s
            FULL JOIN (SELECT t.currency, t.old_total FROM migration.total AS t
                WHERE t.run_id = p_run) AS c USING (currency)
            WHERE coalesce(s.held, 0) <> coalesce(c.old_total, 0))
$$;

CREATE FUNCTION migration.guard_mode_change() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM migration.run AS r WHERE r.id = NEW.run_id
            AND r.use_kind = 'mode_change' AND r.environment = 'live' AND r.state = 'prepared'
            AND r.prepared_by NOT IN (NEW.first_staff, NEW.second_staff)) THEN
        RAISE EXCEPTION 'not a change of mode of two other persons' USING ERRCODE = 'WC003';
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'comparing' THEN
            RAISE EXCEPTION 'a change of mode begins by comparing' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.run_id <> OLD.run_id OR (OLD.state <> 'comparing'
            AND (NEW.attempt, NEW.first_staff, NEW.second_staff)
                IS DISTINCT FROM (OLD.attempt, OLD.first_staff, OLD.second_staff))
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN
            (('comparing', 'agreed'), ('agreed', 'in_effect'), ('agreed', 'comparing')))
        OR (OLD.state = 'comparing' AND NEW.state = 'agreed'
            AND NOT migration.mode_agrees(NEW.run_id, NEW.attempt)) THEN
        RAISE EXCEPTION 'the balances differ or the step is not allowed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_mode_change BEFORE INSERT OR UPDATE ON migration.mode_change
    FOR EACH ROW EXECUTE FUNCTION migration.guard_mode_change();

CREATE FUNCTION migration.guard_mode_balance() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM migration.mode_change AS m WHERE m.run_id = NEW.run_id
            AND m.attempt = NEW.attempt AND m.state = 'comparing')
        OR (TG_OP = 'UPDATE' AND (NEW.run_id, NEW.attempt, NEW.wallet, NEW.currency,
            NEW.before_minor) IS DISTINCT FROM
            (OLD.run_id, OLD.attempt, OLD.wallet, OLD.currency, OLD.before_minor)) THEN
        RAISE EXCEPTION 'what was compared stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_mode_balance BEFORE INSERT OR UPDATE ON migration.mode_balance
    FOR EACH ROW EXECUTE FUNCTION migration.guard_mode_balance();

CREATE TABLE migration.export (
    cause_id          uuid        NOT NULL,
    id                uuid        PRIMARY KEY,
    run_id            uuid        NOT NULL REFERENCES migration.run,
    state             text        NOT NULL
        CHECK (state IN ('started', 'delivered', 'confirmed', 'deleted')),
    due_at            timestamptz NOT NULL,
    manifest_hash     text,
    files             text,
    delivered_at      timestamptz,
    confirmation_hash text CHECK (confirmation_hash ~ '^[0-9a-f]{64}$'),
    confirmed_by      text,
    second_by         text,
    retention_until   timestamptz,
    erased            bigint CHECK (erased >= 0),
    deleted_at        timestamptz,
    certificate       text,
    CHECK (state = 'started' OR (manifest_hash IS NOT NULL AND files IS NOT NULL)),
    CHECK (state IN ('started', 'delivered') OR (confirmation_hash IS NOT NULL
        AND confirmed_by IS NOT NULL AND second_by IS NOT NULL AND second_by <> confirmed_by
        AND retention_until IS NOT NULL)),
    CHECK (state <> 'deleted' OR erased IS NOT NULL)
);
CREATE INDEX export_waiting ON migration.export (state, id)
    WHERE state IN ('started', 'confirmed');
SELECT kit.keep('migration.export', 'state');

CREATE FUNCTION migration.guard_export() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'started' THEN
            RAISE EXCEPTION 'an export begins unfinished' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.run_id, NEW.due_at) IS DISTINCT FROM (OLD.id, OLD.run_id, OLD.due_at)
        OR (OLD.state <> 'started' AND (NEW.manifest_hash, NEW.files, NEW.delivered_at)
            IS DISTINCT FROM (OLD.manifest_hash, OLD.files, OLD.delivered_at))
        OR (OLD.state IN ('confirmed', 'deleted') AND (NEW.confirmation_hash, NEW.confirmed_by,
            NEW.second_by, NEW.retention_until) IS DISTINCT FROM (OLD.confirmation_hash,
            OLD.confirmed_by, OLD.second_by, OLD.retention_until))
        OR OLD.state = 'deleted'
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN
            (('started', 'delivered'), ('delivered', 'confirmed'), ('confirmed', 'deleted'))) THEN
        RAISE EXCEPTION 'no such change of an export' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.state = 'started' AND NEW.state = 'delivered' THEN
        NEW.delivered_at := transaction_timestamp();
    END IF;
    -- MIG-082: not before the legal retention ends, by the time of the database, and not while
    -- money of a customer is on its way.
    IF NEW.state <> OLD.state AND NEW.state IN ('confirmed', 'deleted') AND (
        NEW.retention_until IS NULL OR NEW.retention_until > transaction_timestamp()
        OR EXISTS (SELECT FROM migration.switch AS s
            WHERE s.state = 'switching' OR s.going_back)
        OR EXISTS (SELECT FROM migration.run AS r
            WHERE r.environment = 'live' AND r.state = 'running')) THEN
        RAISE EXCEPTION 'not to be deleted' USING ERRCODE = 'WC003';
    END IF;
    NEW.deleted_at := NULL;
    NEW.certificate := NULL;
    IF NEW.state = 'deleted' THEN
        NEW.deleted_at := transaction_timestamp();
        NEW.certificate := jsonb_build_object('exportId', NEW.id, 'manifestSha256',
            NEW.manifest_hash, 'confirmationSha256', NEW.confirmation_hash, 'retentionEnded',
            NEW.retention_until, 'confirmedBy', jsonb_build_array(NEW.confirmed_by,
            NEW.second_by), 'erasedObjects', NEW.erased, 'deletedAt', NEW.deleted_at)::text;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_export BEFORE INSERT OR UPDATE ON migration.export
    FOR EACH ROW EXECUTE FUNCTION migration.guard_export();

GRANT EXECUTE ON FUNCTION migration.mode_agrees(uuid, uuid)
    TO migration_write, migration_read;

-- Once a deletion is confirmed nobody moves in: what came after the export would be lost.
CREATE OR REPLACE FUNCTION migration.may_switch(p_party text) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT NOT (SELECT o.halted FROM migration.rollout AS o)
        AND NOT EXISTS (SELECT FROM migration.export AS e
            WHERE e.state IN ('confirmed', 'deleted'))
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
