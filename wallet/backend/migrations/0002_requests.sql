-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Requests that change state, each with its idempotency key and its first answer. The key is
-- unique for principal and operation, so two transactions with the same key cannot both complete.

-- An answer that stands is never replaced, and no request is forgotten before its time.
CREATE FUNCTION kit.guard_request() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.kept_until IS NULL OR OLD.kept_until > transaction_timestamp() THEN
            RAISE EXCEPTION 'request is still kept' USING ERRCODE = 'WC003';
        END IF;
        RETURN OLD;
    END IF;
    IF OLD.answer IS NOT NULL
        OR (NEW.key, NEW.principal, NEW.op, NEW.content, NEW.first_at)
            IS DISTINCT FROM (OLD.key, OLD.principal, OLD.op, OLD.content, OLD.first_at)
        OR NEW.kept_until IS DISTINCT FROM OLD.kept_until THEN
        RAISE EXCEPTION 'request has its answer' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;

CREATE FUNCTION kit.equip_requests(module text) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    EXECUTE format($sql$
        CREATE TABLE %1$I.kit_requests (
            key uuid NOT NULL,
            principal text NOT NULL CHECK (principal ~ '^[a-z][a-z0-9_-]{0,63}$'),
            op text NOT NULL CHECK (op ~ '^[a-z][a-z_-]{0,39}[.][A-Za-z][A-Za-z0-9_]{0,59}$'),
            content bytea NOT NULL CHECK (octet_length(content) = 32),
            refused boolean,
            answer bytea CHECK (octet_length(answer) <= 65536),
            first_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
            -- Empty for a key that is kept for ever, as those of movements are.
            kept_until timestamptz CHECK (kept_until >= first_at + interval '7 days'),
            cause_id uuid NOT NULL,
            PRIMARY KEY (key, principal, op),
            CHECK ((refused IS NULL) = (answer IS NULL))
        );
        COMMENT ON TABLE %1$I.kit_requests IS 'First answer to each request that changes state.';
        CREATE INDEX kit_requests_past ON %1$I.kit_requests (kept_until)
            WHERE kept_until IS NOT NULL;
        SELECT kit.keep('%1$I.kit_requests', 'passing');
        CREATE TRIGGER kit_guard BEFORE UPDATE OR DELETE ON %1$I.kit_requests
            FOR EACH ROW EXECUTE FUNCTION kit.guard_request();
        ALTER TABLE %1$I.kit_requests ENABLE ALWAYS TRIGGER kit_guard;
    $sql$, module);
END;
$$;

SELECT kit.equip_requests(name) FROM kit.modules;
