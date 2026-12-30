-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The cell that a release belongs to, the chain of active releases, the results of trials and the
-- record of every change (CFG-006, 007, 031).

CREATE TABLE config.cell (
    one boolean PRIMARY KEY DEFAULT true CHECK (one),
    institution text NOT NULL CHECK (institution ~ '^ins_[0-9a-hjkmnp-tv-z]{26}$'),
    environment text NOT NULL CHECK (environment IN ('test', 'live')),
    cause_id uuid NOT NULL
);
SELECT kit.keep('config.cell', 'history');
REVOKE INSERT ON config.cell FROM config_write;

ALTER TABLE config.release
    ADD COLUMN institution text NOT NULL,
    ADD COLUMN environment text NOT NULL,
    ADD COLUMN chain_hash bytea,
    ADD CONSTRAINT release_chained CHECK ((state IN ('active', 'replaced')) = (chain_hash IS NOT NULL));

CREATE TABLE config.trial (
    kind text NOT NULL CHECK (kind ~ '^[a-z_]{1,40}$'),
    content_hash bytea NOT NULL CHECK (length(content_hash) = 32),
    run text NOT NULL CHECK (run IN ('trial', 'silent')),
    result bytea NOT NULL CHECK (length(result) <= 262144),
    recorded_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    cause_id uuid NOT NULL,
    PRIMARY KEY (kind, content_hash, run)
);
SELECT kit.keep('config.trial', 'history');

-- A release names its cell, and no other; one of another cell is refused (WLT-1558).
CREATE FUNCTION config.bind_release() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    here config.cell%ROWTYPE;
    before bytea;
BEGIN
    SELECT * INTO here FROM config.cell;
    IF here.institution IS NULL
        OR coalesce(NEW.institution, here.institution) <> here.institution
        OR coalesce(NEW.environment, here.environment) <> here.environment THEN
        RAISE EXCEPTION 'the release is not of this cell' USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'INSERT' THEN
        NEW.institution := here.institution;
        NEW.environment := here.environment;
        NEW.chain_hash := NULL;
        RETURN NEW;
    END IF;
    IF NEW.state = 'active' AND OLD.state <> 'active' THEN
        SELECT r.chain_hash INTO before FROM config.release r
        WHERE r.snapshot_number = NEW.snapshot_number - 1;
        NEW.chain_hash := sha256(coalesce(before, ''::bytea) || config.digest(NEW.id)
            || convert_to(NEW.snapshot_number || ' ' || NEW.institution || ' ' || NEW.environment, 'UTF8'));
    ELSIF NEW.chain_hash IS DISTINCT FROM OLD.chain_hash THEN
        RAISE EXCEPTION 'the chain is not written by hand' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.state = 'checked' AND EXISTS (SELECT FROM config.member m
        WHERE m.release_id = NEW.id
            AND m.kind IN ('limits', 'fees', 'commission', 'rates', 'risk_rules')
            AND NOT EXISTS (SELECT FROM config.trial t
                WHERE t.kind = m.kind AND t.content_hash = m.content_hash AND t.run = 'trial')) THEN
        RAISE EXCEPTION 'the trial of this content is missing' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER b_cell BEFORE INSERT OR UPDATE ON config.release
    FOR EACH ROW EXECUTE FUNCTION config.bind_release();
ALTER TABLE config.release ENABLE ALWAYS TRIGGER b_cell;

-- Who changed what, when, to which content and why.
CREATE TABLE config.audit (
    at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    principal text NOT NULL,
    object text NOT NULL,
    action text NOT NULL,
    content_hash bytea NOT NULL,
    reason text,
    cause_id uuid NOT NULL,
    PRIMARY KEY (cause_id, object, action, content_hash)
);
CREATE INDEX audit_by_object ON config.audit (object, at);
SELECT kit.keep('config.audit', 'history');
REVOKE INSERT ON config.audit FROM config_write;

CREATE FUNCTION config.note() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    fact jsonb := to_jsonb(NEW);
    hash bytea;
BEGIN
    IF TG_TABLE_NAME = 'release' THEN
        hash := config.digest((fact ->> 'id')::uuid);
    ELSIF fact ? 'content_hash' THEN
        hash := decode(substr(fact ->> 'content_hash', 3), 'hex');
    ELSE
        hash := sha256(convert_to((fact - 'cause_id')::text, 'UTF8'));
    END IF;
    INSERT INTO config.audit (principal, object, action, content_hash, reason)
    SELECT c.principal,
        TG_TABLE_NAME || ' ' || coalesce(fact ->> 'id', fact ->> 'kind', fact ->> 'name', fact ->> 'item', 'cell'),
        coalesce(fact ->> 'state', lower(TG_OP)), hash, fact ->> 'reason'
    FROM kit.causes c WHERE c.id = kit.current_cause()
    ON CONFLICT DO NOTHING;
    RETURN NULL;
END $$;
CREATE TRIGGER z_note AFTER INSERT OR UPDATE ON config.release
    FOR EACH ROW EXECUTE FUNCTION config.note();
CREATE TRIGGER z_note AFTER INSERT ON config.document_version
    FOR EACH ROW EXECUTE FUNCTION config.note();
CREATE TRIGGER z_note AFTER INSERT ON config.trial
    FOR EACH ROW EXECUTE FUNCTION config.note();
CREATE TRIGGER z_note AFTER INSERT ON config.cell
    FOR EACH ROW EXECUTE FUNCTION config.note();
ALTER TABLE config.release ENABLE ALWAYS TRIGGER z_note;
ALTER TABLE config.document_version ENABLE ALWAYS TRIGGER z_note;
ALTER TABLE config.trial ENABLE ALWAYS TRIGGER z_note;
ALTER TABLE config.cell ENABLE ALWAYS TRIGGER z_note;
