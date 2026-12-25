-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Releases and activation (CFG-010 to 018): the moves of a release that the module may ask for,
-- one scheduled version of a document, and replaced releases.

-- The order of the documents must not depend on the collation of the database.
CREATE OR REPLACE FUNCTION config.digest(release uuid) RETURNS bytea
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT sha256(convert_to(coalesce(string_agg(
        kind || ' ' || name || ' ' || number || ' ' || encode(content_hash, 'hex'),
        E'\n' ORDER BY kind COLLATE "C", name COLLATE "C"), ''), 'UTF8'))
    FROM config.member WHERE release_id = release
$$;

-- Only one version of a document is scheduled at a time (CFG-015).
CREATE FUNCTION config.check_schedule() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(hashtextextended('config activation', 0));
    IF EXISTS (SELECT FROM config.member m
        JOIN config.member o ON o.kind = m.kind AND o.name = m.name AND o.release_id <> m.release_id
        JOIN config.release r ON r.id = o.release_id AND r.state = 'scheduled'
        WHERE m.release_id = NEW.id) THEN
        RAISE EXCEPTION 'another version is scheduled' USING ERRCODE = 'unique_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER c_schedule BEFORE UPDATE ON config.release
    FOR EACH ROW WHEN (NEW.state = 'scheduled' AND OLD.state <> 'scheduled')
    EXECUTE FUNCTION config.check_schedule();
ALTER TABLE config.release ENABLE ALWAYS TRIGGER c_schedule;

-- Schedules, activates or returns a release; nothing where its state or tag has changed. The
-- triggers of the table still hold: approvals, the time, the order of the versions.
CREATE FUNCTION config.advance(p_release uuid, p_etag bigint, p_state text, p_at timestamptz)
RETURNS bigint LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    tag bigint;
BEGIN
    PERFORM pg_advisory_xact_lock(hashtextextended('config activation', 0));
    IF p_state IS NULL OR p_state NOT IN ('draft', 'scheduled', 'active') THEN
        RAISE EXCEPTION 'not a move of the module' USING ERRCODE = 'check_violation';
    END IF;
    UPDATE config.release SET state = p_state, etag = etag + 1,
        effective_at = CASE p_state WHEN 'scheduled' THEN p_at ELSE effective_at END
    WHERE id = p_release AND (p_etag IS NULL OR etag = p_etag)
        AND state = ANY (CASE p_state WHEN 'scheduled' THEN ARRAY['approved']
            WHEN 'active' THEN ARRAY['scheduled'] ELSE ARRAY['checked', 'scheduled'] END)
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
GRANT EXECUTE ON FUNCTION config.advance(uuid, bigint, text, timestamptz) TO config_write;
