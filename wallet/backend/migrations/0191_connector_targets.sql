-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A delivery names its target (connectors.md §3.8, CNX-076): an active one of the calling
-- owner on this connector, sent only while it is as it was when the call was stored. Each
-- target has attempts and a breaker of its own.

-- Rises with every change of what was approved.
ALTER TABLE connector.target ADD COLUMN version bigint NOT NULL DEFAULT 1;

CREATE FUNCTION connector.guard_target_version() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.way, NEW.host, NEW.port, NEW.path, NEW.sign_in_name, NEW.host_key_sha256,
            NEW.public_key, NEW.evidence, NEW.subject)
        IS DISTINCT FROM (OLD.way, OLD.host, OLD.port, OLD.path, OLD.sign_in_name,
            OLD.host_key_sha256, OLD.public_key, OLD.evidence, OLD.subject) THEN
        IF NEW.state = 'active' THEN
            RAISE EXCEPTION 'a changed target is pending' USING ERRCODE = 'WC003';
        END IF;
        NEW.version := OLD.version + 1;
    ELSE
        NEW.version := OLD.version;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER version BEFORE UPDATE ON connector.target
    FOR EACH ROW EXECUTE FUNCTION connector.guard_target_version();

ALTER TABLE connector.call
    ADD COLUMN target_ref text REFERENCES connector.target,
    ADD COLUMN target_version bigint,
    ADD CHECK ((target_ref IS NULL) = (target_version IS NULL));
CREATE INDEX call_target ON connector.call (target_ref) WHERE target_ref IS NOT NULL;

CREATE FUNCTION connector.guard_call_target() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF (NEW.target_ref, NEW.target_version)
            IS DISTINCT FROM (OLD.target_ref, OLD.target_version) THEN
            RAISE EXCEPTION 'what a call asks never changes' USING ERRCODE = 'WC003';
        END IF;
        IF NOT (OLD.state = 'waiting' AND NEW.state = 'sending') THEN
            RETURN NEW;
        END IF;
    END IF;
    IF (NEW.operation LIKE 'Deliver%') <> (NEW.target_ref IS NOT NULL) THEN
        RAISE EXCEPTION 'a delivery and only a delivery names a target' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.target_ref IS NOT NULL AND NOT EXISTS (SELECT 1 FROM connector.target AS t
            WHERE t.target_ref = NEW.target_ref AND t.owner = NEW.owner
                AND t.connector_id = NEW.connector_id AND t.state = 'active'
                AND t.version = NEW.target_version) THEN
        RAISE EXCEPTION 'the target is not an active one of this owner' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER target BEFORE INSERT OR UPDATE ON connector.call
    FOR EACH ROW EXECUTE FUNCTION connector.guard_call_target();

ALTER TABLE connector.attempt ADD COLUMN target_ref text;
CREATE INDEX attempt_target ON connector.attempt (target_ref, answered_at)
    WHERE target_ref IS NOT NULL AND answered_at IS NOT NULL;

CREATE FUNCTION connector.attempt_target() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    NEW.target_ref := (SELECT c.target_ref FROM connector.call AS c WHERE c.id = NEW.call_id);
    RETURN NEW;
END;
$$;
CREATE TRIGGER target BEFORE INSERT ON connector.attempt
    FOR EACH ROW EXECUTE FUNCTION connector.attempt_target();
