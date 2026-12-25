-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The window of a customer (reach.md §3.2) and what was refused (RCH-074, RCH-075, RCH-078).
-- One window for a person; the database takes only the changes that the document draws.
-- Class of advisory locks: 7321 the window of one person.

CREATE TABLE reach.membership (
    party_id uuid PRIMARY KEY,
    window_code text NOT NULL CHECK (window_code ~ '^[a-z][a-z0-9_]{0,39}$'),
    state text NOT NULL CHECK (state IN ('none', 'member', 'leaving')),
    updated_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    cause_id uuid NOT NULL
);
SELECT kit.keep('reach.membership', 'passing');
REVOKE DELETE ON reach.membership FROM reach_write;

CREATE FUNCTION reach.guard_membership() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'member' THEN
            RAISE EXCEPTION 'a window is joined first' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.party_id <> OLD.party_id
        OR (NEW.window_code <> OLD.window_code AND OLD.state <> 'none')
        OR (OLD.state, NEW.state) NOT IN (('none', 'member'), ('member', 'leaving'),
            ('leaving', 'member'), ('leaving', 'none')) THEN
        RAISE EXCEPTION 'the window does not change so' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER reach_guard BEFORE INSERT OR UPDATE ON reach.membership
    FOR EACH ROW EXECUTE FUNCTION reach.guard_membership();
ALTER TABLE reach.membership ENABLE ALWAYS TRIGGER reach_guard;

CREATE FUNCTION reach.lock_party(p_party uuid) RETURNS uuid
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7321, hashtext(p_party::text));
    RETURN p_party;
END;
$$;
GRANT EXECUTE ON FUNCTION reach.lock_party(uuid) TO reach_write;

-- Counts without any party: refused sales and refused merchant categories of a window.
CREATE TABLE reach.refusal_count (
    window_code text NOT NULL CHECK (window_code ~ '^[a-z][a-z0-9_]{0,39}$'),
    day date NOT NULL DEFAULT current_date,
    kind text NOT NULL CHECK (kind IN ('sale', 'category')),
    code text NOT NULL CHECK (code ~ '^[A-Za-z0-9_.:-]{1,100}$'),
    total bigint NOT NULL DEFAULT 1 CHECK (total > 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (window_code, day, kind, code)
);
SELECT kit.keep('reach.refusal_count', 'state');

CREATE INDEX sale_window ON reach.sale (window_code);
