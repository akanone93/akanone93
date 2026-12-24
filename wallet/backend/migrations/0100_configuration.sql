-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Configuration: releases, document versions and approvals (CFG-001 to 007).
--
-- A version is never changed or removed, by no role. A change of a draft is a new version. The
-- role of the module writes drafts and marks them checked; it has no way to approve, schedule
-- or activate, so that a taken-over program cannot make a rule. The triggers below hold these
-- rules for every role, the owner included.
SELECT kit.add_module('config');
SELECT kit.add_part('staff', '{config}', '{}');

CREATE TABLE config.release (
    id uuid PRIMARY KEY,
    title text NOT NULL CHECK (length(title) <= 200),
    reason text NOT NULL CHECK (length(reason) BETWEEN 1 AND 500),
    state text NOT NULL DEFAULT 'draft' CHECK (state IN
        ('draft', 'checked', 'approved', 'scheduled', 'active', 'replaced', 'withdrawn')),
    created_by text NOT NULL CHECK (created_by ~ '^stf_[0-9a-hjkmnp-tv-z]{26}$'),
    effective_at timestamptz,
    snapshot_number bigint UNIQUE CHECK (snapshot_number > 0),
    etag bigint NOT NULL DEFAULT 1,
    cause_id uuid NOT NULL,
    CONSTRAINT release_numbered CHECK ((state IN ('active', 'replaced')) = (snapshot_number IS NOT NULL)),
    CONSTRAINT release_timed CHECK (state NOT IN ('scheduled', 'active', 'replaced') OR effective_at IS NOT NULL)
);
CREATE INDEX release_by_state ON config.release (state);
SELECT kit.keep('config.release', 'state');

CREATE TABLE config.document_version (
    id uuid PRIMARY KEY,
    release_id uuid NOT NULL REFERENCES config.release (id),
    kind text NOT NULL CHECK (kind ~ '^[a-z_]{1,40}$'),
    name text NOT NULL CHECK (name ~ '^[A-Za-z0-9_.-]{1,64}$'),
    number bigint NOT NULL,
    schema_version integer NOT NULL CHECK (schema_version > 0),
    content bytea NOT NULL CHECK (length(content) BETWEEN 2 AND 262144),
    content_hash bytea NOT NULL GENERATED ALWAYS AS (sha256(content)) STORED,
    base_version uuid REFERENCES config.document_version (id),
    created_by text NOT NULL CHECK (created_by ~ '^stf_[0-9a-hjkmnp-tv-z]{26}$'),
    reason text NOT NULL CHECK (length(reason) BETWEEN 1 AND 500),
    created_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    cause_id uuid NOT NULL,
    UNIQUE (kind, name, number)
);
CREATE INDEX document_of_release ON config.document_version (release_id, kind, name, number);
SELECT kit.keep('config.document_version', 'history');

CREATE TABLE config.approval (
    release_id uuid NOT NULL REFERENCES config.release (id),
    digest bytea NOT NULL CHECK (length(digest) = 32),
    signer text NOT NULL CHECK (signer ~ '^stf_[0-9a-hjkmnp-tv-z]{26}$'),
    cause_id uuid NOT NULL,
    PRIMARY KEY (release_id, digest, signer)
);
SELECT kit.keep('config.approval', 'history');
REVOKE INSERT ON config.approval FROM config_write;

-- The members of a release: the newest version of each document that was put into it.
CREATE VIEW config.member WITH (security_invoker = true) AS
    SELECT DISTINCT ON (release_id, kind, name) *
    FROM config.document_version ORDER BY release_id, kind, name, number DESC;
GRANT SELECT ON config.member TO config_read, config_write;

-- What an approval covers.
CREATE FUNCTION config.digest(release uuid) RETURNS bytea
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT sha256(convert_to(coalesce(string_agg(
        kind || ' ' || name || ' ' || number || ' ' || encode(content_hash, 'hex'),
        E'\n' ORDER BY kind, name), ''), 'UTF8'))
    FROM config.member WHERE release_id = release
$$;
GRANT EXECUTE ON FUNCTION config.digest(uuid) TO config_read, config_write;

-- A version joins a release only while that is a draft, and takes the next number.
CREATE FUNCTION config.number_version() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    state_now text;
BEGIN
    SELECT r.state INTO state_now FROM config.release AS r WHERE r.id = NEW.release_id FOR UPDATE;
    IF state_now IS DISTINCT FROM 'draft' THEN
        RAISE EXCEPTION 'the release is no draft' USING ERRCODE = 'check_violation';
    END IF;
    PERFORM pg_advisory_xact_lock(hashtextextended('config ' || NEW.kind || ' ' || NEW.name, 0));
    SELECT coalesce(max(v.number), 0) + 1 INTO NEW.number
    FROM config.document_version AS v WHERE v.kind = NEW.kind AND v.name = NEW.name;
    RETURN NEW;
END $$;
CREATE TRIGGER a_number BEFORE INSERT ON config.document_version
    FOR EACH ROW EXECUTE FUNCTION config.number_version();
ALTER TABLE config.document_version ENABLE ALWAYS TRIGGER a_number;

-- The approver is never an author.
CREATE FUNCTION config.check_approval() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT FROM config.release r WHERE r.id = NEW.release_id AND r.created_by = NEW.signer)
        OR EXISTS (SELECT FROM config.document_version v
            WHERE v.release_id = NEW.release_id AND v.created_by = NEW.signer) THEN
        RAISE EXCEPTION 'an author cannot approve' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.digest IS DISTINCT FROM config.digest(NEW.release_id) THEN
        RAISE EXCEPTION 'the approval covers other content' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER a_author BEFORE INSERT ON config.approval
    FOR EACH ROW EXECUTE FUNCTION config.check_approval();
ALTER TABLE config.approval ENABLE ALWAYS TRIGGER a_author;

-- The states of CFG §3.1, and who may reach which.
CREATE FUNCTION config.check_state() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    move text;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'draft' OR NEW.effective_at IS NOT NULL THEN
            RAISE EXCEPTION 'a release starts as a draft' USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.title, NEW.reason, NEW.created_by)
        IS DISTINCT FROM (OLD.id, OLD.title, OLD.reason, OLD.created_by) THEN
        RAISE EXCEPTION 'a release keeps its facts' USING ERRCODE = 'check_violation';
    END IF;
    move := OLD.state || '>' || NEW.state;
    IF move NOT IN ('draft>draft', 'draft>checked', 'checked>draft', 'checked>approved',
        'approved>scheduled', 'scheduled>active', 'scheduled>draft', 'active>replaced',
        'draft>withdrawn', 'checked>withdrawn', 'approved>withdrawn', 'scheduled>withdrawn') THEN
        RAISE EXCEPTION 'the state does not allow this' USING ERRCODE = 'check_violation';
    END IF;
    IF current_user = 'config_write'
        AND (NEW.state IN ('approved', 'scheduled', 'active', 'replaced')
            OR NEW.effective_at IS DISTINCT FROM OLD.effective_at
            OR NEW.snapshot_number IS DISTINCT FROM OLD.snapshot_number) THEN
        RAISE EXCEPTION 'the module cannot approve or activate' USING ERRCODE = 'insufficient_privilege';
    END IF;
    IF NEW.state IN ('approved', 'scheduled', 'active')
        AND (SELECT count(*) FROM config.approval a
            WHERE a.release_id = NEW.id AND a.digest = config.digest(NEW.id)) < 2 THEN
        RAISE EXCEPTION 'two approvals are needed' USING ERRCODE = 'check_violation';
    END IF;
    IF NEW.state = 'active' THEN
        -- One activation at a time, in the order of the numbers.
        PERFORM pg_advisory_xact_lock(hashtextextended('config activation', 0));
        IF NEW.effective_at > clock_timestamp() THEN
            RAISE EXCEPTION 'the time is not reached' USING ERRCODE = 'check_violation';
        END IF;
        IF EXISTS (SELECT FROM config.member m
            JOIN config.document_version v ON v.kind = m.kind AND v.name = m.name AND v.number >= m.number
            JOIN config.release r ON r.id = v.release_id AND r.snapshot_number IS NOT NULL
            WHERE m.release_id = NEW.id) THEN
            RAISE EXCEPTION 'a newer version was in force' USING ERRCODE = 'check_violation';
        END IF;
        SELECT coalesce(max(r.snapshot_number), 0) + 1 INTO NEW.snapshot_number FROM config.release r;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER a_state BEFORE INSERT OR UPDATE ON config.release
    FOR EACH ROW EXECUTE FUNCTION config.check_state();
ALTER TABLE config.release ENABLE ALWAYS TRIGGER a_state;
