-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The passes that have changed something, so that the nonce of a pass counts once (PRF-016).

-- A pass that is noted is never changed, and is removed only after nobody can use it.
CREATE FUNCTION kit.guard_pass() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.until < transaction_timestamp() + interval '65 seconds' THEN
            RAISE EXCEPTION 'pass is noted too briefly' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF TG_OP = 'DELETE' AND OLD.until < transaction_timestamp() THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION 'pass is still kept' USING ERRCODE = 'WC003';
END;
$$;

CREATE FUNCTION kit.equip_passes(module text) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    EXECUTE format($sql$
        CREATE TABLE %1$I.kit_passes (
            session uuid NOT NULL,
            nonce uuid NOT NULL,
            op text NOT NULL CHECK (op ~ '^[a-z][a-z_-]{0,39}[.][A-Za-z][A-Za-z0-9_]{0,59}$'),
            key uuid NOT NULL,
            until timestamptz NOT NULL,
            cause_id uuid NOT NULL,
            PRIMARY KEY (session, nonce, op)
        );
        COMMENT ON TABLE %1$I.kit_passes IS 'Passes that have changed something.';
        CREATE INDEX kit_passes_past ON %1$I.kit_passes (until);
        SELECT kit.keep('%1$I.kit_passes', 'passing');
        CREATE TRIGGER kit_guard BEFORE INSERT OR UPDATE OR DELETE ON %1$I.kit_passes
            FOR EACH ROW EXECUTE FUNCTION kit.guard_pass();
        ALTER TABLE %1$I.kit_passes ENABLE ALWAYS TRIGGER kit_guard;
    $sql$, module);
END;
$$;

SELECT kit.equip_passes(name) FROM kit.modules;
