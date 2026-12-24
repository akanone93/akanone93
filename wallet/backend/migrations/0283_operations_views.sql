-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Customer views (OPS-013 to 020). The times are the database's own.
CREATE TABLE operations.view (
    id uuid PRIMARY KEY,
    person_id text NOT NULL,
    party_id text NOT NULL,
    role_code text NOT NULL,
    reason text NOT NULL CHECK (reason IN ('case', 'call', 'review', 'request', 'audit')),
    subject_id text NOT NULL,
    opened_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL,
    closed_at timestamptz,
    shown text NOT NULL CHECK (shown IN ('all', 'actions_only', 'none')),
    restriction text NOT NULL CHECK (restriction IN ('', 'aml', 'insider')),
    cause_id uuid NOT NULL,
    CHECK (reason NOT IN ('case', 'review') OR subject_id <> ''),
    CHECK (shown = 'none' OR (reason <> 'audit' AND restriction = '')),
    CHECK (expires_at BETWEEN opened_at + interval '1 minute' AND opened_at + interval '1 hour')
);
CREATE INDEX view_person ON operations.view (person_id, party_id, expires_at);
CREATE INDEX view_party ON operations.view (party_id, opened_at, id);
SELECT kit.keep('operations.view', 'state');

-- A view begins now and can only be closed, once.
CREATE FUNCTION operations.guard_view() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.opened_at <> transaction_timestamp() OR NEW.closed_at IS NOT NULL THEN
            RAISE EXCEPTION 'a view begins now' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.closed_at IS NOT NULL OR NEW.closed_at IS DISTINCT FROM transaction_timestamp()
        OR (NEW.id, NEW.person_id, NEW.party_id, NEW.reason, NEW.subject_id, NEW.opened_at,
            NEW.expires_at, NEW.shown, NEW.restriction, NEW.role_code)
        IS DISTINCT FROM (OLD.id, OLD.person_id, OLD.party_id, OLD.reason, OLD.subject_id,
            OLD.opened_at, OLD.expires_at, OLD.shown, OLD.restriction, OLD.role_code) THEN
        RAISE EXCEPTION 'a view cannot change so' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_view BEFORE INSERT OR UPDATE ON operations.view
    FOR EACH ROW EXECUTE FUNCTION operations.guard_view();

-- One row for each full value asked for: the field and the reason, never the value.
CREATE TABLE operations.reveal (
    id uuid PRIMARY KEY,
    view_id uuid NOT NULL REFERENCES operations.view (id),
    person_id text NOT NULL,
    field text NOT NULL,
    reason text NOT NULL,
    hourly_max integer NOT NULL CHECK (hourly_max BETWEEN 1 AND 100),
    at timestamptz NOT NULL,
    cause_id uuid NOT NULL
);
CREATE INDEX reveal_person ON operations.reveal (person_id, at);
CREATE INDEX reveal_view ON operations.reveal (view_id);
SELECT kit.keep('operations.reveal', 'history');

CREATE FUNCTION operations.guard_reveal() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7383, hashtext(NEW.person_id));
    NEW.at := clock_timestamp();
    IF (SELECT count(*) FROM operations.reveal AS r WHERE r.person_id = NEW.person_id
            AND r.at > NEW.at - interval '1 hour') >= NEW.hourly_max
        OR NOT EXISTS (SELECT FROM operations.view AS v WHERE v.id = NEW.view_id
            AND v.person_id = NEW.person_id AND v.closed_at IS NULL
            AND v.expires_at > transaction_timestamp()) THEN
        RETURN NULL;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_reveal BEFORE INSERT ON operations.reveal
    FOR EACH ROW EXECUTE FUNCTION operations.guard_reveal();
