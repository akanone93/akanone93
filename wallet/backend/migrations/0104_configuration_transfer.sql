-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Promotion, import and going back (CFG-050 to 052): where a release came from, the key of the
-- request that made it, and no new content for a promoted one.
ALTER TABLE config.release
    ADD COLUMN intent text UNIQUE,
    ADD COLUMN intent_hash text,
    ADD COLUMN source_environment text CHECK (source_environment = 'test'),
    ADD COLUMN package_hash bytea CHECK (length(package_hash) = 32),
    ADD COLUMN going_back boolean NOT NULL DEFAULT false;

CREATE FUNCTION config.keep_origin() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF OLD.intent IS NOT NULL AND (NEW.intent, NEW.intent_hash, NEW.source_environment,
            NEW.package_hash, NEW.going_back)
        IS DISTINCT FROM (OLD.intent, OLD.intent_hash, OLD.source_environment,
            OLD.package_hash, OLD.going_back) THEN
        RAISE EXCEPTION 'a release keeps its origin' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER d_origin BEFORE UPDATE ON config.release
    FOR EACH ROW EXECUTE FUNCTION config.keep_origin();
ALTER TABLE config.release ENABLE ALWAYS TRIGGER d_origin;

CREATE FUNCTION config.closed_release() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT FROM config.release r
        WHERE r.id = NEW.release_id AND r.source_environment IS NOT NULL) THEN
        RAISE EXCEPTION 'a promoted release is not edited' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER b_closed BEFORE INSERT ON config.document_version
    FOR EACH ROW EXECUTE FUNCTION config.closed_release();
ALTER TABLE config.document_version ENABLE ALWAYS TRIGGER b_closed;
