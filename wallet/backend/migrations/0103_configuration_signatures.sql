-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Signatures and the emergency switch (CFG-040 to 048). The database holds what it can prove:
-- two signers who wrote nothing of the content, over its digest, for the change that is open.
-- Whether a signature is good is checked by the module and again by every part.
ALTER TABLE config.release
    ADD COLUMN effect text CHECK (effect IN ('tightens', 'neutral', 'loosens')),
    ADD COLUMN change_id uuid,
    ADD COLUMN not_before timestamptz,
    ADD CONSTRAINT release_signed CHECK (state NOT IN ('approved', 'scheduled', 'active', 'replaced')
        OR (effect IS NOT NULL AND change_id IS NOT NULL AND not_before IS NOT NULL)),
    ADD CONSTRAINT release_not_early CHECK (state NOT IN ('scheduled', 'active', 'replaced')
        OR effective_at >= not_before);
CREATE INDEX release_open ON config.release (id) WHERE change_id IS NOT NULL;

ALTER TABLE config.approval
    ADD COLUMN change_id uuid NOT NULL,
    ADD COLUMN key_id text NOT NULL CHECK (length(key_id) BETWEEN 1 AND 64),
    ADD COLUMN signature bytea NOT NULL CHECK (length(signature) BETWEEN 1 AND 1024),
    ADD COLUMN signed_at timestamptz NOT NULL,
    DROP CONSTRAINT approval_pkey,
    ADD PRIMARY KEY (release_id, change_id, digest, signer);

CREATE OR REPLACE FUNCTION config.check_state() RETURNS trigger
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
    IF move NOT IN ('draft>draft', 'draft>checked', 'checked>draft', 'checked>checked', 'checked>approved',
        'approved>draft',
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
            WHERE a.release_id = NEW.id AND a.change_id = NEW.change_id
                AND a.digest = config.digest(NEW.id)) < 2 THEN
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

-- Opens a change for a checked release; nothing where its state or tag has changed.
CREATE FUNCTION config.submit(p_release uuid, p_etag bigint, p_change uuid, p_effect text, p_not_before timestamptz)
RETURNS bigint LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    UPDATE config.release SET change_id = p_change, effect = p_effect, not_before = p_not_before,
        etag = etag + 1
    WHERE id = p_release AND etag = p_etag AND state = 'checked'
    RETURNING etag;
$$;

-- Keeps a signature of the open change over the content as it is.
CREATE FUNCTION config.approve(p_release uuid, p_change uuid, p_signer text, p_key text, p_signature bytea, p_signed_at timestamptz)
RETURNS bigint LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO config.approval (release_id, change_id, digest, signer, key_id, signature, signed_at)
    SELECT r.id, r.change_id, config.digest(r.id), p_signer, p_key, p_signature, p_signed_at
    FROM config.release r WHERE r.id = p_release AND r.change_id = p_change AND r.state = 'checked'
    ON CONFLICT DO NOTHING;
    SELECT count(*) FROM config.approval a WHERE a.release_id = p_release AND a.change_id = p_change;
$$;

CREATE OR REPLACE FUNCTION config.advance(p_release uuid, p_etag bigint, p_state text, p_at timestamptz)
RETURNS bigint LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    tag bigint;
BEGIN
    PERFORM pg_advisory_xact_lock(hashtextextended('config activation', 0));
    IF p_state IS NULL OR p_state NOT IN ('draft', 'approved', 'scheduled', 'active') THEN
        RAISE EXCEPTION 'not a move of the module' USING ERRCODE = 'check_violation';
    END IF;
    UPDATE config.release SET state = p_state, etag = etag + 1,
        effective_at = CASE p_state WHEN 'scheduled' THEN p_at ELSE effective_at END,
        -- The signatures of a change that ended never count again (CFG-043).
        change_id = CASE p_state WHEN 'draft' THEN NULL ELSE change_id END
    WHERE id = p_release AND (p_etag IS NULL OR etag = p_etag)
        AND state = ANY (CASE p_state WHEN 'approved' THEN ARRAY['checked']
            WHEN 'scheduled' THEN ARRAY['approved'] WHEN 'active' THEN ARRAY['scheduled']
            ELSE ARRAY['checked', 'approved', 'scheduled'] END)
    RETURNING etag INTO tag;
    IF tag IS NOT NULL AND p_state = 'active' THEN
        -- A release is replaced when a newer version of each of its documents is in force.
        UPDATE config.release AS o SET state = 'replaced', etag = o.etag + 1
        WHERE o.state = 'active' AND o.id <> p_release AND NOT EXISTS (
            SELECT FROM config.member m WHERE m.release_id = o.id AND NOT EXISTS (
                SELECT FROM config.document_version n JOIN config.release r ON r.id = n.release_id
                WHERE n.kind = m.kind AND n.name = m.name AND n.number > m.number
                    AND r.snapshot_number IS NOT NULL));
    END IF;
    RETURN tag;
END $$;
GRANT EXECUTE ON FUNCTION config.submit(uuid, bigint, uuid, text, timestamptz),
    config.approve(uuid, uuid, text, text, bytea, timestamptz) TO config_write;

-- The emergency switch (CFG-044): it only takes away. Off needs one person, clearing it two.
CREATE TABLE config.feature_state (
    name text PRIMARY KEY CHECK (name ~ '^[A-Za-z0-9_.-]{1,64}$'),
    emergency_off boolean NOT NULL,
    by_staff text NOT NULL CHECK (by_staff ~ '^stf_[0-9a-hjkmnp-tv-z]{26}$'),
    second_staff text CHECK (second_staff ~ '^stf_[0-9a-hjkmnp-tv-z]{26}$'),
    reason text NOT NULL CHECK (length(reason) BETWEEN 1 AND 500),
    at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    cause_id uuid NOT NULL,
    CONSTRAINT feature_on_needs_two CHECK (emergency_off
        OR (second_staff IS NOT NULL AND second_staff <> by_staff))
);
CREATE INDEX feature_off ON config.feature_state (name) WHERE emergency_off;
SELECT kit.keep('config.feature_state', 'state');
CREATE TRIGGER z_note AFTER INSERT OR UPDATE ON config.feature_state
    FOR EACH ROW EXECUTE FUNCTION config.note();
ALTER TABLE config.feature_state ENABLE ALWAYS TRIGGER z_note;
