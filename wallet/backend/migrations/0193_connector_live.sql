-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What the use of a connector in `live` rests on (connectors.md §15.2): no simulator, and a
-- passed report about exactly its version, build and behaviour settings. A release signed
-- before the one in force replaces nothing.

ALTER TABLE connector.registration
    ADD COLUMN env text NOT NULL DEFAULT 'test' CHECK (env IN ('test', 'live')),
    ADD COLUMN simulator boolean NOT NULL DEFAULT false,
    ADD COLUMN behaviour_hash text CHECK (behaviour_hash ~ '^[0-9a-f]{64}$'),
    ADD COLUMN report_id uuid REFERENCES connector.conformance_report,
    ADD COLUMN signed_at timestamptz,
    ADD CONSTRAINT no_simulator_in_live CHECK (NOT (env = 'live' AND simulator));
CREATE INDEX registration_report ON connector.registration (report_id)
    WHERE report_id IS NOT NULL;

CREATE FUNCTION connector.guard_live() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND (NEW.env <> OLD.env OR NEW.signed_at < OLD.signed_at
            OR (OLD.signed_at IS NOT NULL AND NEW.signed_at IS NULL)) THEN
        RAISE EXCEPTION 'the registration in force is newer' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.env <> 'live' OR NEW.use <> 'active' THEN
        RETURN NEW;
    END IF;
    IF TG_OP = 'UPDATE' AND (NEW.use, NEW.version, NEW.build_id, NEW.behaviour_hash,
            NEW.report_id) IS NOT DISTINCT FROM
        (OLD.use, OLD.version, OLD.build_id, OLD.behaviour_hash, OLD.report_id) THEN
        RETURN NEW;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM connector.conformance_report AS c WHERE c.id = NEW.report_id
            AND c.passed AND c.version = NEW.version
            AND c.build_id = encode(NEW.build_id, 'hex')
            AND c.behaviour_hash = NEW.behaviour_hash) THEN
        RAISE EXCEPTION 'no passed report for this registration' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER live BEFORE INSERT OR UPDATE ON connector.registration
    FOR EACH ROW EXECUTE FUNCTION connector.guard_live();

-- `DeliverDayExport` goes to the address of the general ledger, not to a target.
CREATE OR REPLACE FUNCTION connector.guard_call_target() RETURNS trigger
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
    IF (NEW.operation LIKE 'Deliver%' AND NEW.operation <> 'DeliverDayExport')
        <> (NEW.target_ref IS NOT NULL) THEN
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
