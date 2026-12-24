-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The institution, maintenance notices and daily alerts (CFG-091 to 104).
CREATE TABLE config.institution (
    one boolean PRIMARY KEY DEFAULT true CHECK (one),
    id uuid NOT NULL,
    code text NOT NULL CHECK (code ~ '^[a-z0-9-]{3,32}$'),
    legal_name text NOT NULL CHECK (length(legal_name) BETWEEN 1 AND 200),
    country text NOT NULL CHECK (country ~ '^[A-Z]{2}$'),
    organisation_ref text NOT NULL CHECK (organisation_ref ~ '^[A-Za-z0-9_.-]{1,64}$'),
    state text NOT NULL DEFAULT 'created' CHECK (state IN
        ('created', 'configuring', 'testing', 'live', 'suspended', 'closing', 'closed')),
    -- Viewing can never be listed.
    suspended_functions text[] NOT NULL DEFAULT '{add_money,send,borrow,register}'
        CHECK (suspended_functions <@ ARRAY['add_money', 'send', 'borrow', 'register', 'withdraw', 'sign_in']),
    closing_date date,
    changed_by text,
    second_by text,
    reason text CHECK (length(reason) BETWEEN 1 AND 500),
    etag bigint NOT NULL DEFAULT 1,
    cause_id uuid NOT NULL,
    CONSTRAINT institution_two_people CHECK (state NOT IN ('live', 'suspended', 'closing')
        OR (second_by IS NOT NULL AND changed_by IS NOT NULL AND second_by <> changed_by)),
    CONSTRAINT institution_closing CHECK (state <> 'closing' OR closing_date IS NOT NULL)
);
SELECT kit.keep('config.institution', 'state');

CREATE FUNCTION config.check_institution() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'created' THEN
            RAISE EXCEPTION 'an institution begins created' USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.code, NEW.country) IS DISTINCT FROM (OLD.id, OLD.code, OLD.country)
        OR NEW.state <> OLD.state AND (OLD.state || '>' || NEW.state) NOT IN (
            'created>configuring', 'configuring>testing', 'testing>configuring', 'testing>live',
            'live>suspended', 'suspended>live', 'live>closing', 'suspended>closing', 'closing>closed') THEN
        RAISE EXCEPTION 'the states do not allow this' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER a_state BEFORE INSERT OR UPDATE ON config.institution
    FOR EACH ROW EXECUTE FUNCTION config.check_institution();
ALTER TABLE config.institution ENABLE ALWAYS TRIGGER a_state;

CREATE TABLE config.maintenance (
    id text PRIMARY KEY CHECK (id ~ '^cfg_[0-9a-hjkmnp-tv-z]{26}$'),
    services text[] NOT NULL CHECK (cardinality(services) <= 50),
    starts_at timestamptz NOT NULL,
    ends_at timestamptz NOT NULL,
    text_keys text[] NOT NULL CHECK (cardinality(text_keys) BETWEEN 1 AND 20),
    state text NOT NULL CHECK (state IN ('announced', 'running', 'ended', 'cancelled')),
    changed_by text NOT NULL,
    reason text NOT NULL CHECK (length(reason) BETWEEN 1 AND 500),
    intent text NOT NULL UNIQUE,
    cause_id uuid NOT NULL,
    CONSTRAINT maintenance_order CHECK (ends_at > starts_at)
);
CREATE INDEX maintenance_open ON config.maintenance (ends_at) WHERE state IN ('announced', 'running');
SELECT kit.keep('config.maintenance', 'state');

CREATE FUNCTION config.check_notice() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' AND NEW.state IN ('announced', 'running') THEN
        RETURN NEW;
    END IF;
    IF TG_OP = 'INSERT' OR (NEW.id, NEW.services, NEW.starts_at, NEW.ends_at, NEW.text_keys)
            IS DISTINCT FROM (OLD.id, OLD.services, OLD.starts_at, OLD.ends_at, OLD.text_keys)
        OR (OLD.state || '>' || NEW.state) NOT IN
            ('announced>running', 'announced>cancelled', 'announced>ended', 'running>ended') THEN
        RAISE EXCEPTION 'the notice does not allow this' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER a_state BEFORE INSERT OR UPDATE ON config.maintenance
    FOR EACH ROW EXECUTE FUNCTION config.check_notice();
ALTER TABLE config.maintenance ENABLE ALWAYS TRIGGER a_state;

-- One alert of a kind a day.
CREATE TABLE config.alert (
    kind text NOT NULL CHECK (kind ~ '^[a-z_]{1,40}$'),
    day date NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (kind, day)
);
SELECT kit.keep('config.alert', 'history');

CREATE TRIGGER z_note AFTER INSERT OR UPDATE ON config.institution
    FOR EACH ROW EXECUTE FUNCTION config.note();
CREATE TRIGGER z_note AFTER INSERT OR UPDATE ON config.maintenance
    FOR EACH ROW EXECUTE FUNCTION config.note();
ALTER TABLE config.institution ENABLE ALWAYS TRIGGER z_note;
ALTER TABLE config.maintenance ENABLE ALWAYS TRIGGER z_note;
