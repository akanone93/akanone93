-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Work that a module does later or that must be done once. A job belongs to the holder with the
-- highest fence; what an earlier holder still tries is refused.

-- A job that is done stays so and is kept for 7 days, so that its key cannot be used again.
CREATE FUNCTION kit.guard_job() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.state <> 'done' OR OLD.ended_at > transaction_timestamp() - interval '7 days' THEN
            RAISE EXCEPTION 'job is still kept' USING ERRCODE = 'WC003';
        END IF;
        RETURN OLD;
    END IF;
    IF OLD.state = 'done' OR NEW.fence < OLD.fence
        OR (NEW.id, NEW.name, NEW.key, NEW.content, NEW.trace)
            IS DISTINCT FROM (OLD.id, OLD.name, OLD.key, OLD.content, OLD.trace) THEN
        RAISE EXCEPTION 'job goes back' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;

CREATE FUNCTION kit.equip_jobs(module text) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    EXECUTE format($sql$
        CREATE TABLE %1$I.kit_jobs (
            id uuid PRIMARY KEY DEFAULT uuidv7(),
            name text NOT NULL
                CHECK (name ~ '^[a-z][a-z_-]{0,39}[.][A-Za-z][A-Za-z0-9_]{0,59}$'),
            key text NOT NULL CHECK (key ~ '^[A-Za-z0-9:_.-]{1,100}$'),
            content bytea NOT NULL CHECK (octet_length(content) <= 16384),
            trace bytea NOT NULL CHECK (octet_length(trace) = 16),
            state text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'done', 'failed')),
            attempts integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
            fence bigint NOT NULL DEFAULT 0,
            due_at timestamptz NOT NULL,
            reason text CHECK (reason ~ '^[a-z][a-z0-9_]{0,63}$'),
            ended_at timestamptz,
            cause_id uuid NOT NULL,
            CONSTRAINT kit_jobs_once UNIQUE (name, key),
            CHECK ((state = 'open') = (ended_at IS NULL)),
            CHECK (state <> 'failed' OR reason IS NOT NULL)
        );
        COMMENT ON TABLE %1$I.kit_jobs IS 'Work to be done later or once, with its failures.';
        CREATE INDEX kit_jobs_due ON %1$I.kit_jobs (due_at) WHERE state = 'open';
        CREATE INDEX kit_jobs_failed ON %1$I.kit_jobs (id) WHERE state = 'failed';
        CREATE INDEX kit_jobs_past ON %1$I.kit_jobs (ended_at) WHERE state = 'done';
        SELECT kit.keep('%1$I.kit_jobs', 'passing');
        CREATE TRIGGER kit_guard BEFORE UPDATE OR DELETE ON %1$I.kit_jobs
            FOR EACH ROW EXECUTE FUNCTION kit.guard_job();
        ALTER TABLE %1$I.kit_jobs ENABLE ALWAYS TRIGGER kit_guard;
    $sql$, module);
END;
$$;

SELECT kit.equip_jobs(name) FROM kit.modules;
