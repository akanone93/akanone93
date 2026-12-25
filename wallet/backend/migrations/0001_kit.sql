-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The ground of every database: roles, causes, and tables that refuse a change without a cause.
-- Later migrations only call kit.add_module, kit.add_part and kit.keep. The runner refuses a
-- migration after which a table is not kept or a role has a right it must not have.

DROP SCHEMA public;

ALTER DEFAULT PRIVILEGES REVOKE EXECUTE ON FUNCTIONS FROM PUBLIC;
ALTER DEFAULT PRIVILEGES REVOKE USAGE ON TYPES FROM PUBLIC;

DO $$
BEGIN
    EXECUTE format('REVOKE ALL ON DATABASE %I FROM PUBLIC', current_database());
END;
$$;

CREATE SCHEMA kit;

-- Roles belong to the server and may exist already from another database.
CREATE FUNCTION kit.add_role(role_name text, sign_in boolean) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF role_name !~ '^[a-z][a-z0-9_]{1,50}$' OR role_name ~ '^pg_' OR role_name = 'wallet_owner' THEN
        RAISE EXCEPTION 'name of a role refused' USING ERRCODE = 'invalid_name';
    END IF;
    IF EXISTS (SELECT FROM pg_roles WHERE rolname = role_name) THEN
        RETURN;
    END IF;
    EXECUTE format(
        'CREATE ROLE %I %s NOINHERIT NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS',
        role_name, CASE WHEN sign_in THEN 'LOGIN' ELSE 'NOLOGIN' END);
END;
$$;

-- wallet_part: what every part may do besides the work of its modules, namely open a cause.
-- wallet_cause: owns the functions that write causes, and has no right on any table of a module.
SELECT kit.add_role('wallet_part', false), kit.add_role('wallet_cause', false);
GRANT wallet_cause TO wallet_owner WITH INHERIT TRUE, SET TRUE;

CREATE TABLE kit.causes (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    xid xid8 NOT NULL DEFAULT pg_current_xact_id(),
    part text NOT NULL DEFAULT session_user,
    instance text NOT NULL CHECK (instance ~ '^[A-Za-z0-9][A-Za-z0-9._-]{0,99}$'),
    build bytea NOT NULL CHECK (octet_length(build) = 32),
    op text NOT NULL CHECK (op ~ '^[a-z][a-z_-]{0,39}[.][A-Za-z][A-Za-z0-9_]{0,59}$'),
    trace bytea NOT NULL CHECK (octet_length(trace) = 16),
    request bytea NOT NULL CHECK (octet_length(request) = 32),
    principal text NOT NULL CHECK (principal ~ '^[a-z][a-z0-9_-]{0,63}$'),
    proof_class text CHECK (proof_class IN (
        'person', 'company', 'mandate', 'code', 'inbound', 'card', 'origin', 'rule', 'staff',
        'debit')),
    proof_hash bytea CHECK (octet_length(proof_hash) = 32),
    CHECK ((proof_class IS NULL) = (proof_hash IS NULL)),
    -- One cause for each transaction. The time tells transactions of a restored database apart.
    CONSTRAINT causes_one_per_transaction UNIQUE (xid, at)
);
COMMENT ON TABLE kit.causes IS 'Why data was changed: one row for each transaction that writes.';

-- One row for each statement; the numbers of a cause are their sums. Only the database counts.
CREATE TABLE kit.changes (
    cause_id uuid NOT NULL,
    seq bigint GENERATED ALWAYS AS IDENTITY,
    relation text NOT NULL,
    added bigint NOT NULL CHECK (added >= 0),
    changed bigint NOT NULL CHECK (changed >= 0),
    removed bigint NOT NULL CHECK (removed >= 0),
    PRIMARY KEY (cause_id, seq)
);
COMMENT ON TABLE kit.changes IS 'How many rows of which table were changed under a cause.';

CREATE FUNCTION kit.open_cause(
    instance text, build bytea, op text, trace bytea, request bytea, principal text,
    proof_class text, proof_hash bytea
) RETURNS uuid
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO kit.causes (instance, build, op, trace, request, principal, proof_class, proof_hash)
    VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
    RETURNING id;
$$;

-- The cause of the running transaction, or an error.
CREATE FUNCTION kit.current_cause() RETURNS uuid
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found_id uuid;
BEGIN
    SELECT c.id INTO found_id FROM kit.causes AS c
    WHERE c.xid = pg_current_xact_id() AND c.at = transaction_timestamp();
    IF found_id IS NULL THEN
        RAISE EXCEPTION 'change of data without a cause' USING ERRCODE = 'WC001';
    END IF;
    RETURN found_id;
END;
$$;

-- Each row carries the cause of the transaction that wrote it last. A row that names another
-- cause is refused, never corrected.
CREATE FUNCTION kit.check_cause() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    current_id uuid := kit.current_cause();
BEGIN
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    IF NEW.cause_id IS NOT NULL AND NEW.cause_id <> current_id
        AND (TG_OP = 'INSERT' OR NEW.cause_id <> OLD.cause_id) THEN
        RAISE EXCEPTION 'cause of another transaction' USING ERRCODE = 'WC002';
    END IF;
    NEW.cause_id := current_id;
    RETURN NEW;
END;
$$;

CREATE FUNCTION kit.count_rows() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    amount bigint;
BEGIN
    SELECT count(*) INTO amount FROM touched_rows;
    IF amount > 0 THEN
        INSERT INTO kit.changes (cause_id, relation, added, changed, removed)
        VALUES (
            kit.current_cause(),
            TG_TABLE_SCHEMA || '.' || TG_TABLE_NAME,
            CASE WHEN TG_OP = 'INSERT' THEN amount ELSE 0 END,
            CASE WHEN TG_OP = 'UPDATE' THEN amount ELSE 0 END,
            CASE WHEN TG_OP = 'DELETE' THEN amount ELSE 0 END);
    END IF;
    RETURN NULL;
END;
$$;

CREATE FUNCTION kit.refuse_statement() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    RAISE EXCEPTION 'this table does not allow %', TG_OP USING ERRCODE = 'WC003';
END;
$$;

GRANT USAGE, CREATE ON SCHEMA kit TO wallet_cause;
GRANT SELECT, INSERT ON kit.causes, kit.changes TO wallet_cause;
ALTER FUNCTION kit.open_cause(text, bytea, text, bytea, bytea, text, text, bytea)
    OWNER TO wallet_cause;
ALTER FUNCTION kit.current_cause() OWNER TO wallet_cause;
ALTER FUNCTION kit.check_cause() OWNER TO wallet_cause;
ALTER FUNCTION kit.count_rows() OWNER TO wallet_cause;
REVOKE CREATE ON SCHEMA kit FROM wallet_cause;
GRANT USAGE ON SCHEMA kit TO wallet_part;
GRANT EXECUTE ON FUNCTION kit.open_cause(text, bytea, text, bytea, bytea, text, text, bytea)
    TO wallet_part;

-- history: rows are only added. state: rows are added and changed, never removed.
-- passing: rows may also be removed, for example keys of requests after their time.
CREATE TYPE kit.keeping AS ENUM ('history', 'state', 'passing');

-- Every table of a module is handed to this function once, right after it was created. It needs
-- the column "cause_id uuid NOT NULL". The function attaches the refusals and grants the rights.
CREATE FUNCTION kit.keep(target regclass, kind kit.keeping) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    module text;
    refused text;
    rights text;
    trigger_name text;
BEGIN
    SELECT n.nspname INTO module FROM pg_class AS c
    JOIN pg_namespace AS n ON n.oid = c.relnamespace WHERE c.oid = target;
    refused := CASE kind
        WHEN 'history' THEN 'UPDATE OR DELETE OR TRUNCATE'
        WHEN 'state' THEN 'DELETE OR TRUNCATE'
        WHEN 'passing' THEN 'TRUNCATE' END;
    rights := CASE kind
        WHEN 'history' THEN 'SELECT, INSERT'
        WHEN 'state' THEN 'SELECT, INSERT, UPDATE'
        WHEN 'passing' THEN 'SELECT, INSERT, UPDATE, DELETE' END;
    -- Triggers fire in the order of their names, so nothing changes the row after kit_z_cause.
    EXECUTE format('CREATE TRIGGER kit_z_cause BEFORE INSERT OR UPDATE OR DELETE ON %s
        FOR EACH ROW EXECUTE FUNCTION kit.check_cause()', target);
    EXECUTE format('CREATE TRIGGER kit_added AFTER INSERT ON %s REFERENCING NEW TABLE
        AS touched_rows FOR EACH STATEMENT EXECUTE FUNCTION kit.count_rows()', target);
    EXECUTE format('CREATE TRIGGER kit_changed AFTER UPDATE ON %s REFERENCING NEW TABLE
        AS touched_rows FOR EACH STATEMENT EXECUTE FUNCTION kit.count_rows()', target);
    EXECUTE format('CREATE TRIGGER kit_removed AFTER DELETE ON %s REFERENCING OLD TABLE
        AS touched_rows FOR EACH STATEMENT EXECUTE FUNCTION kit.count_rows()', target);
    EXECUTE format('CREATE TRIGGER kit_refused BEFORE %s ON %s
        FOR EACH STATEMENT EXECUTE FUNCTION kit.refuse_statement()', refused, target);
    FOREACH trigger_name IN ARRAY
        ARRAY['kit_z_cause', 'kit_added', 'kit_changed', 'kit_removed', 'kit_refused']
    LOOP
        EXECUTE format('ALTER TABLE %s ENABLE ALWAYS TRIGGER %I', target, trigger_name);
    END LOOP;
    IF module <> 'kit' THEN
        EXECUTE format('GRANT %s ON %s TO %I', rights, target, module || '_write');
        EXECUTE format('GRANT SELECT ON %s TO %I', target, module || '_read');
    END IF;
END;
$$;

CREATE TRIGGER kit_refused BEFORE UPDATE OR DELETE OR TRUNCATE ON kit.causes
    FOR EACH STATEMENT EXECUTE FUNCTION kit.refuse_statement();
ALTER TABLE kit.causes ENABLE ALWAYS TRIGGER kit_refused;
CREATE TRIGGER kit_refused BEFORE UPDATE OR DELETE OR TRUNCATE ON kit.changes
    FOR EACH STATEMENT EXECUTE FUNCTION kit.refuse_statement();
ALTER TABLE kit.changes ENABLE ALWAYS TRIGGER kit_refused;

CREATE TABLE kit.migrations (
    number integer PRIMARY KEY CHECK (number > 0),
    name text NOT NULL,
    hash bytea NOT NULL CHECK (octet_length(hash) = 32),
    cause_id uuid NOT NULL
);
SELECT kit.keep('kit.migrations', 'history');

CREATE TABLE kit.modules (
    name text PRIMARY KEY CHECK (name ~ '^[a-z][a-z_]{1,30}$' AND name <> 'kit'),
    cause_id uuid NOT NULL
);
SELECT kit.keep('kit.modules', 'history');

-- A module gets one schema and two roles: <module>_write for its transactions and <module>_read
-- for reading only. Neither can sign in, and neither has a right outside its schema. Each function
-- kit.equip_<subject>(module) of a later migration adds tables that every module has.
CREATE FUNCTION kit.add_module(module text) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    equips text;
BEGIN
    INSERT INTO kit.modules (name) VALUES (module);
    PERFORM kit.add_role(module || '_write', false), kit.add_role(module || '_read', false);
    EXECUTE format('CREATE SCHEMA %I', module);
    EXECUTE format('GRANT USAGE ON SCHEMA %I TO %I, %I', module, module || '_write',
        module || '_read');
    FOR equips IN
        SELECT p.proname FROM pg_proc AS p JOIN pg_namespace AS n ON n.oid = p.pronamespace
        WHERE n.nspname = 'kit' AND p.proname ~ '^equip_' ORDER BY p.proname
    LOOP
        EXECUTE format('SELECT kit.%I($1)', equips) USING module;
    END LOOP;
END;
$$;

-- A part signs in with its own role. By itself it can only open a cause; for each statement it
-- takes on the role of one of its modules.
CREATE FUNCTION kit.add_part(part text, writes text[], reads text[]) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    module text;
BEGIN
    PERFORM kit.add_role(part, true);
    EXECUTE format('GRANT CONNECT ON DATABASE %I TO %I', current_database(), part);
    EXECUTE format('GRANT wallet_part TO %I WITH INHERIT TRUE, SET FALSE', part);
    FOREACH module IN ARRAY writes LOOP
        EXECUTE format('GRANT %I TO %I WITH INHERIT FALSE, SET TRUE', module || '_write', part);
    END LOOP;
    FOREACH module IN ARRAY writes || reads LOOP
        EXECUTE format('GRANT %I TO %I WITH INHERIT FALSE, SET TRUE', module || '_read', part);
    END LOOP;
END;
$$;
