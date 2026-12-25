-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The signed lists of staff (proofs §2.4, IDN-054, IDN-051): the keys that sign tokens and how
-- far the lists have told. The times of a key are those of the database.

CREATE TABLE staff.token_key (
    cause_id uuid NOT NULL,
    name text PRIMARY KEY CHECK (name ~ '^[A-Za-z0-9_-]{1,100}$'),
    public_key bytea NOT NULL CHECK (octet_length(public_key) = 65),
    -- When a published list first held it: it signs identity.keyOverlap later.
    listed_at timestamptz,
    ended_at timestamptz,
    -- Ended after a break-in: every session from before has to sign in again.
    broken boolean NOT NULL DEFAULT false CHECK (NOT broken OR ended_at IS NOT NULL)
);
COMMENT ON TABLE staff.token_key IS 'Public keys that sign session tokens.';
CREATE INDEX token_key_listed ON staff.token_key (listed_at) WHERE ended_at IS NULL;
CREATE INDEX token_key_broken ON staff.token_key (ended_at) WHERE broken;

CREATE FUNCTION staff.guard_token_key() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.listed_at IS NOT NULL OR NEW.ended_at IS NOT NULL THEN
            RAISE EXCEPTION 'a key begins unlisted' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.name, NEW.public_key) IS DISTINCT FROM (OLD.name, OLD.public_key)
        OR (OLD.listed_at IS NOT NULL AND NEW.listed_at IS DISTINCT FROM OLD.listed_at)
        OR (OLD.ended_at IS NOT NULL AND (NEW.ended_at, NEW.broken)
            IS DISTINCT FROM (OLD.ended_at, OLD.broken) AND NOT (NEW.broken AND NOT OLD.broken
                AND NEW.ended_at = OLD.ended_at)) THEN
        RAISE EXCEPTION 'a key does not change' USING ERRCODE = 'WC003';
    END IF;
    IF OLD.listed_at IS NULL AND NEW.listed_at IS NOT NULL THEN
        NEW.listed_at := statement_timestamp();
    END IF;
    IF OLD.ended_at IS NULL AND NEW.ended_at IS NOT NULL THEN
        NEW.ended_at := statement_timestamp();
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON staff.token_key
    FOR EACH ROW EXECUTE FUNCTION staff.guard_token_key();
ALTER TABLE staff.token_key ENABLE ALWAYS TRIGGER guard;
SELECT kit.keep('staff.token_key', 'state');

-- One row. `at` is taken before a list is made and never goes back.
CREATE TABLE staff.list_state (
    cause_id uuid NOT NULL,
    one boolean PRIMARY KEY CHECK (one),
    at timestamptz NOT NULL
);
COMMENT ON TABLE staff.list_state IS 'How far the signed lists have told.';

CREATE FUNCTION staff.guard_list_state() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.at < OLD.at THEN
        RAISE EXCEPTION 'a list never goes back' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE UPDATE ON staff.list_state
    FOR EACH ROW EXECUTE FUNCTION staff.guard_list_state();
ALTER TABLE staff.list_state ENABLE ALWAYS TRIGGER guard;
SELECT kit.keep('staff.list_state', 'state');

CREATE INDEX session_ended ON staff.session (ended_at) WHERE ended_at IS NOT NULL;
