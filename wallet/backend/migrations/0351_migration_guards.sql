-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What no statement of the module can do: the states of a run, what is fixed by the
-- approval, one opening balance for a wallet and two signatures on the totals.

CREATE FUNCTION migration.guard_run() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'prepared' OR NEW.approved_by IS NOT NULL THEN
            RAISE EXCEPTION 'a run begins prepared' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.use_kind, NEW.environment, NEW.updates, NEW.prepared_by, NEW.object_types)
        IS DISTINCT FROM
        (OLD.id, OLD.use_kind, OLD.environment, OLD.updates, OLD.prepared_by, OLD.object_types)
        OR (OLD.approved_by IS NOT NULL AND (NEW.approved_by, NEW.approved_digest, NEW.generation)
            IS DISTINCT FROM (OLD.approved_by, OLD.approved_digest, OLD.generation))
        OR OLD.state IN ('finished', 'rolled_back') AND NEW.state <> OLD.state
    THEN
        RAISE EXCEPTION 'what was decided on a run stays' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state THEN
        IF (OLD.state, NEW.state) NOT IN (('prepared', 'checked'), ('checked', 'prepared'),
            ('checked', 'trial'), ('trial', 'prepared'), ('trial', 'approved'),
            ('approved', 'running'), ('running', 'compared'), ('running', 'failed'),
            ('running', 'rolled_back'), ('compared', 'accepted'), ('compared', 'rolled_back'),
            ('accepted', 'finished'), ('failed', 'running'), ('failed', 'rolled_back'))
        THEN
            RAISE EXCEPTION 'no such transition of a run' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.environment = 'live' AND NEW.state IN ('trial', 'approved', 'running')
            AND NOT migration.proven(NEW.id) THEN
            RAISE EXCEPTION 'a live run needs both trials' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.state IN ('approved', 'running')
            AND NEW.approved_digest IS DISTINCT FROM migration.files_digest(NEW.id) THEN
            RAISE EXCEPTION 'the files are not the approved ones' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.state = 'approved' AND (NEW.report_hash IS NULL OR EXISTS (SELECT FROM migration.match AS m
            WHERE m.run_id = NEW.id AND m.generation = NEW.generation AND m.state = 'open')) THEN
            RAISE EXCEPTION 'approval needs the report and every match decided' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.state = 'compared' AND (NOT migration.balanced(NEW.id) OR EXISTS (
            SELECT FROM migration.line AS l WHERE l.run_id = NEW.id
                AND l.generation = NEW.generation AND l.result IS NULL)) THEN
            RAISE EXCEPTION 'totals differ or lines are open' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.state = 'accepted' AND (migration.unexplained(NEW.id) > 0
            OR NOT migration.balanced(NEW.id) OR migration.signatures(NEW.id) < 2) THEN
            RAISE EXCEPTION 'not to be accepted' USING ERRCODE = 'WC003';
        END IF;
        IF NEW.state IN ('finished', 'rolled_back') THEN
            NEW.ended_at := transaction_timestamp();
        END IF;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_run BEFORE INSERT OR UPDATE ON migration.run
    FOR EACH ROW EXECUTE FUNCTION migration.guard_run();

-- A file changes only before approval; it is marked deleted only after the run ended.
CREATE FUNCTION migration.guard_file() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    now_state text;
BEGIN
    SELECT r.state INTO now_state FROM migration.run AS r WHERE r.id = NEW.run_id;
    IF TG_OP = 'UPDATE' AND (NEW.run_id, NEW.object_type, NEW.version, NEW.reference, NEW.sha256, NEW.size)
        IS NOT DISTINCT FROM (OLD.run_id, OLD.object_type, OLD.version, OLD.reference, OLD.sha256, OLD.size)
    THEN
        IF now_state NOT IN ('finished', 'rolled_back') THEN
            RAISE EXCEPTION 'the run has not ended' USING ERRCODE = 'WC003';
        END IF;
    ELSIF now_state NOT IN ('prepared', 'checked', 'trial') OR NEW.deleted_at IS NOT NULL THEN
        RAISE EXCEPTION 'the files of this run are fixed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_file BEFORE INSERT OR UPDATE ON migration.file
    FOR EACH ROW EXECUTE FUNCTION migration.guard_file();

CREATE FUNCTION migration.guard_proof() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM migration.run AS r WHERE r.id = NEW.run_id
        AND r.environment = NEW.environment AND r.state = 'checked')
        OR NEW.digest IS DISTINCT FROM migration.files_digest(NEW.run_id) THEN
        RAISE EXCEPTION 'a proof comes from a checked run of its files' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_proof BEFORE INSERT ON migration.proof
    FOR EACH ROW EXECUTE FUNCTION migration.guard_proof();

-- Files, lines and matches change only before approval.
CREATE FUNCTION migration.open_for_files(p_run uuid) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT r.state IN ('prepared', 'checked', 'trial') AND r.approved_by IS NULL
    FROM migration.run AS r WHERE r.id = p_run;
$$;

CREATE FUNCTION migration.ended(p_run uuid) RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT r.state IN ('finished', 'rolled_back') FROM migration.run AS r WHERE r.id = p_run;
$$;

-- A part is written once; only its content is removed: of a refused file, or after the end.
CREATE FUNCTION migration.guard_part() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NOT migration.open_for_files(NEW.run_id) THEN
            RAISE EXCEPTION 'the files of this run are fixed' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.sealed IS NOT NULL
        OR NOT (migration.open_for_files(NEW.run_id) OR migration.ended(NEW.run_id)) THEN
        RAISE EXCEPTION 'a part does not change' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_part BEFORE INSERT OR UPDATE ON migration.part
    FOR EACH ROW EXECUTE FUNCTION migration.guard_part();

CREATE FUNCTION migration.guard_line() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NOT migration.open_for_files(NEW.run_id) THEN
            RAISE EXCEPTION 'the lines of this run are fixed' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.run_id, NEW.generation, NEW.step, NEW.object_type, NEW.line, NEW.key_hash, NEW.content_hash)
        IS DISTINCT FROM
        (OLD.run_id, OLD.generation, OLD.step, OLD.object_type, OLD.line, OLD.key_hash, OLD.content_hash)
        OR (NEW.sealed IS DISTINCT FROM OLD.sealed
            AND (NEW.sealed IS NOT NULL OR NOT migration.ended(NEW.run_id)))
        OR (OLD.result IS NOT NULL AND (NEW.result, NEW.target, NEW.error_code)
            IS DISTINCT FROM (OLD.result, OLD.target, OLD.error_code))
    THEN
        RAISE EXCEPTION 'a line does not change' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_line BEFORE INSERT OR UPDATE ON migration.line
    FOR EACH ROW EXECUTE FUNCTION migration.guard_line();

-- A decision is one of the candidates and stands before approval only (MIG-023).
CREATE FUNCTION migration.guard_match() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT migration.open_for_files(NEW.run_id)
        OR NEW.party_id IS NOT NULL AND NOT NEW.party_id = ANY (string_to_array(NEW.candidates, ','))
        OR TG_OP = 'UPDATE' AND (NEW.run_id, NEW.generation, NEW.step, NEW.line, NEW.candidates, NEW.attributes)
            IS DISTINCT FROM (OLD.run_id, OLD.generation, OLD.step, OLD.line, OLD.candidates, OLD.attributes)
    THEN
        RAISE EXCEPTION 'no such decision' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_match BEFORE INSERT OR UPDATE ON migration.match
    FOR EACH ROW EXECUTE FUNCTION migration.guard_match();

CREATE FUNCTION migration.guard_imported() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM migration.run AS r WHERE r.id = NEW.run_id AND r.state = 'running'
        AND r.environment = NEW.environment AND (TG_OP = 'INSERT' OR r.updates))
        OR TG_OP = 'UPDATE' AND ((NEW.environment, NEW.object_type, NEW.key_hash, NEW.target)
            IS DISTINCT FROM (OLD.environment, OLD.object_type, OLD.key_hash, OLD.target)
            OR OLD.object_type = 'opening_balance')
    THEN
        RAISE EXCEPTION 'taken over once; changed only by an approved update' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_imported BEFORE INSERT OR UPDATE ON migration.imported
    FOR EACH ROW EXECUTE FUNCTION migration.guard_imported();

CREATE FUNCTION migration.guard_opening() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NOT EXISTS (SELECT FROM migration.run AS r WHERE r.id = NEW.run_id
            AND r.state = 'running' AND r.environment = NEW.environment)
            OR NEW.posted AND NEW.amount <> 0 THEN
            RAISE EXCEPTION 'a balance is reserved by a running run' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.environment, NEW.wallet_id, NEW.run_id, NEW.currency, NEW.amount, NEW.held)
        IS DISTINCT FROM (OLD.environment, OLD.wallet_id, OLD.run_id, OLD.currency, OLD.amount, OLD.held)
        OR OLD.posted AND NOT NEW.posted THEN
        RAISE EXCEPTION 'an opening balance does not change' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_opening BEFORE INSERT OR UPDATE ON migration.opening
    FOR EACH ROW EXECUTE FUNCTION migration.guard_opening();

-- The control totals are those of the request; safeguarded money is noted while the run works.
CREATE FUNCTION migration.guard_total() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM migration.run AS r WHERE r.id = NEW.run_id
        AND r.state = CASE TG_OP WHEN 'INSERT' THEN 'prepared' ELSE 'running' END)
        OR TG_OP = 'INSERT' AND NEW.safeguarded IS NOT NULL
        OR TG_OP = 'UPDATE' AND (NEW.run_id, NEW.currency, NEW.old_total)
            IS DISTINCT FROM (OLD.run_id, OLD.currency, OLD.old_total) THEN
        RAISE EXCEPTION 'a control total does not change' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_total BEFORE INSERT OR UPDATE ON migration.total
    FOR EACH ROW EXECUTE FUNCTION migration.guard_total();

-- Two finance persons, neither the one who prepared, on the totals as they are.
CREATE FUNCTION migration.guard_signature() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM migration.run AS r WHERE r.id = NEW.run_id
        AND r.state = 'compared' AND r.prepared_by <> NEW.signer)
        OR NEW.totals IS DISTINCT FROM migration.totals_hash(NEW.run_id) THEN
        RAISE EXCEPTION 'not a signature of these totals' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_signature BEFORE INSERT ON migration.signature
    FOR EACH ROW EXECUTE FUNCTION migration.guard_signature();

GRANT EXECUTE ON FUNCTION migration.files_digest(uuid), migration.proven(uuid),
    migration.unexplained(uuid), migration.posted(uuid, text), migration.balanced(uuid),
    migration.totals_hash(uuid), migration.signatures(uuid), migration.open_for_files(uuid),
    migration.ended(uuid) TO migration_write, migration_read;
