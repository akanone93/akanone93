-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The chain of records of every instance (proofs §11.2). The database itself refuses a record
-- out of order, a changed or missing one, and a chain that begins again.

CREATE FUNCTION kit.guard_chain() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found_record boolean;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.seq <> 0 OR NEW.sent <> 0 OR NEW.hash <> decode(repeat('00', 32), 'hex') THEN
            RAISE EXCEPTION 'a chain begins empty' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.chain <> OLD.chain OR NEW.part <> OLD.part OR NEW.sent < OLD.sent
        OR NEW.sent > NEW.seq THEN
        RAISE EXCEPTION 'chain is not turned back' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.seq <> OLD.seq OR NEW.hash <> OLD.hash THEN
        EXECUTE format('SELECT EXISTS (SELECT FROM %I.kit_records WHERE chain = $1 AND seq = $2
            AND sha256(convert_to(entry, ''UTF8'')) = $3)', TG_TABLE_SCHEMA)
            INTO found_record USING NEW.chain, NEW.seq, NEW.hash;
        IF NEW.seq <> OLD.seq + 1 OR NOT found_record THEN
            RAISE EXCEPTION 'head without its record' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

CREATE FUNCTION kit.guard_record() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    head record;
    room record;
    told jsonb;
BEGIN
    IF TG_OP = 'UPDATE' THEN
        RAISE EXCEPTION 'a record is not changed' USING ERRCODE = 'WC003';
    END IF;
    EXECUTE format('SELECT seq, hash, sent FROM %I.kit_chains WHERE chain = $1 FOR UPDATE',
        TG_TABLE_SCHEMA) INTO head
        USING CASE TG_OP WHEN 'DELETE' THEN OLD.chain ELSE NEW.chain END;
    IF TG_OP = 'DELETE' THEN
        IF OLD.seq <= head.sent THEN
            RETURN OLD;
        END IF;
        RAISE EXCEPTION 'record is not yet delivered' USING ERRCODE = 'WC003';
    END IF;
    told := (NEW.entry::jsonb ->> 'body')::jsonb;
    IF head.seq IS NULL OR NEW.seq <> head.seq + 1
        OR NEW.entry::jsonb ->> 'seq' IS DISTINCT FROM NEW.seq::text
        OR NEW.entry::jsonb ->> 'prev' IS DISTINCT FROM
            rtrim(translate(encode(head.hash, 'base64'), '+/', '-_'), '=')
        OR told ->> 'kind' IS DISTINCT FROM NEW.kind
        OR (NEW.seq = 1) <> (NEW.kind = 'start') THEN
        RAISE EXCEPTION 'record does not follow its chain' USING ERRCODE = 'WC003';
    END IF;
    EXECUTE format('SELECT waiting, signals FROM %I.kit_record_limit', TG_TABLE_SCHEMA)
        INTO room;
    IF room.waiting IS NULL OR NEW.seq - head.sent >
        (CASE WHEN NEW.kind IN ('signal', 'stop') THEN room.signals ELSE room.waiting END) THEN
        RAISE EXCEPTION 'too many records wait for the watch' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;

CREATE FUNCTION kit.advance_chain() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    EXECUTE format('UPDATE %I.kit_chains SET seq = $2,
        hash = sha256(convert_to($3, ''UTF8'')) WHERE chain = $1', TG_TABLE_SCHEMA)
        USING NEW.chain, NEW.seq, NEW.entry;
    RETURN NULL;
END;
$$;

CREATE FUNCTION kit.equip_records(module text) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    EXECUTE format($sql$
        CREATE TABLE %1$I.kit_chains (
            chain text PRIMARY KEY CHECK (chain ~ '^[a-z0-9_.-]{1,80}$'),
            part text NOT NULL CHECK (part ~ '^[a-z][a-z_-]{0,39}$'),
            seq bigint NOT NULL CHECK (seq >= 0),
            hash bytea NOT NULL CHECK (octet_length(hash) = 32),
            sent bigint NOT NULL CHECK (sent >= 0),
            cause_id uuid NOT NULL
        );
        COMMENT ON TABLE %1$I.kit_chains IS 'Heads of the chains of records.';
        CREATE INDEX kit_chains_waiting ON %1$I.kit_chains (chain) WHERE sent < seq;
        SELECT kit.keep('%1$I.kit_chains', 'state');
        CREATE TRIGGER kit_guard BEFORE INSERT OR UPDATE ON %1$I.kit_chains
            FOR EACH ROW EXECUTE FUNCTION kit.guard_chain();
        ALTER TABLE %1$I.kit_chains ENABLE ALWAYS TRIGGER kit_guard;

        CREATE TABLE %1$I.kit_records (
            chain text NOT NULL,
            seq bigint NOT NULL CHECK (seq > 0),
            kind text NOT NULL CHECK (kind IN ('start', 'stop', 'call', 'denied', 'read',
                'change', 'key', 'permit', 'outside', 'staff', 'config', 'signal', 'decoy')),
            entry text NOT NULL CHECK (octet_length(entry) <= 65536),
            cause_id uuid NOT NULL,
            PRIMARY KEY (chain, seq)
        );
        COMMENT ON TABLE %1$I.kit_records IS 'Records, until the watch has them.';
        SELECT kit.keep('%1$I.kit_records', 'passing');
        CREATE TRIGGER kit_guard BEFORE INSERT OR UPDATE OR DELETE ON %1$I.kit_records
            FOR EACH ROW EXECUTE FUNCTION kit.guard_record();
        CREATE TRIGGER kit_head AFTER INSERT ON %1$I.kit_records
            FOR EACH ROW EXECUTE FUNCTION kit.advance_chain();
        ALTER TABLE %1$I.kit_records ENABLE ALWAYS TRIGGER kit_guard;
        ALTER TABLE %1$I.kit_records ENABLE ALWAYS TRIGGER kit_head;

        CREATE TABLE %1$I.kit_record_limit (
            one boolean PRIMARY KEY CHECK (one),
            waiting bigint NOT NULL CHECK (waiting > 0),
            signals bigint NOT NULL CHECK (signals >= waiting),
            cause_id uuid NOT NULL
        );
        COMMENT ON TABLE %1$I.kit_record_limit IS 'Most records of a chain that may wait.';
        SELECT kit.keep('%1$I.kit_record_limit', 'state');
        REVOKE INSERT, UPDATE ON %1$I.kit_record_limit FROM %2$I;
    $sql$, module, module || '_write');
END;
$$;

-- The limits are the values of the settings `watch.recordsWaiting` and `watch.signalsWaiting`,
-- applied at the installation. The migration has no value of its own: a module without them
-- takes no record.
CREATE FUNCTION kit.set_record_limit(module text, waiting bigint, signals bigint) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    EXECUTE format('INSERT INTO %I.kit_record_limit (one, waiting, signals) VALUES (true, $1, $2)
        ON CONFLICT (one) DO UPDATE SET waiting = $1, signals = $2', module)
        USING waiting, signals;
END;
$$;
REVOKE EXECUTE ON FUNCTION kit.set_record_limit(text, bigint, bigint) FROM PUBLIC;

SELECT kit.equip_records(name) FROM kit.modules;
