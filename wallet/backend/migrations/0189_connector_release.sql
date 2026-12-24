-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Several connectors of one type (connectors.md §3.1, CNX-110 to CNX-112): a call stays with
-- its connector, and a connector with open work is not retired.

ALTER TABLE connector.registration ADD COLUMN draining_since timestamptz;

CREATE FUNCTION connector.open_work(p_connector text, OUT calls integer, OUT callbacks integer,
    OUT files integer) LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT
        (SELECT count(*)::integer FROM connector.call WHERE connector_id = p_connector
            AND state IN ('waiting', 'sending', 'accepted', 'unknown')),
        (SELECT count(*)::integer FROM connector.inbound WHERE connector_id = p_connector
            AND state IN ('stored', 'waiting', 'unmatched')),
        (SELECT count(*)::integer FROM connector.file WHERE connector_id = p_connector
            AND state IN ('received', 'waiting', 'changed', 'processing', 'prepared'));
$$;
GRANT EXECUTE ON FUNCTION connector.open_work(text) TO connector_write, connector_read;

CREATE FUNCTION connector.guard_retire() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.use = 'retired' AND OLD.use <> 'retired' AND EXISTS (SELECT 1
            FROM connector.open_work(NEW.connector_id) AS w
            WHERE w.calls + w.callbacks + w.files > 0) THEN
        RAISE EXCEPTION 'a connector with open work is not retired' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER retire BEFORE UPDATE ON connector.registration
    FOR EACH ROW EXECUTE FUNCTION connector.guard_retire();

CREATE FUNCTION connector.guard_call_connector() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.connector_id <> OLD.connector_id THEN
        RAISE EXCEPTION 'a call stays with its connector' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER stays BEFORE UPDATE ON connector.call
    FOR EACH ROW EXECUTE FUNCTION connector.guard_call_connector();
