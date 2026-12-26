-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The lists that identity has signed (proofs §2.4, IDN-054). The number rises in the row of the
-- state, in the transaction that stores the list: two instances give one row of numbers.

ALTER TABLE identity.list_state ADD COLUMN n bigint NOT NULL DEFAULT 0 CHECK (n >= 0);

CREATE FUNCTION identity.guard_list_number() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (TG_OP = 'INSERT' AND NEW.n <> 0) OR (TG_OP = 'UPDATE' AND NEW.n NOT IN (OLD.n, OLD.n + 1)) THEN
        RAISE EXCEPTION 'the number of a list rises by one' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_number BEFORE INSERT OR UPDATE ON identity.list_state
    FOR EACH ROW EXECUTE FUNCTION identity.guard_list_number();
ALTER TABLE identity.list_state ENABLE ALWAYS TRIGGER guard_number;

CREATE TABLE identity.signed_list (
    cause_id uuid NOT NULL,
    n bigint PRIMARY KEY CHECK (n > 0),
    made_at timestamptz NOT NULL DEFAULT statement_timestamp(),
    list bytea NOT NULL CHECK (octet_length(list) BETWEEN 1 AND 49152)
);
COMMENT ON TABLE identity.signed_list IS 'Signed lists as every part fetches them.';
CREATE INDEX signed_list_made ON identity.signed_list (made_at);

CREATE FUNCTION identity.guard_signed_list() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'UPDATE' THEN
        RAISE EXCEPTION 'a list does not change' USING ERRCODE = 'WC003';
    END IF;
    IF TG_OP = 'DELETE' THEN
        IF OLD.made_at >= statement_timestamp() - interval '10 minutes' THEN
            RAISE EXCEPTION 'a young list stays' USING ERRCODE = 'WC003';
        END IF;
        RETURN OLD;
    END IF;
    IF NEW.n IS DISTINCT FROM (SELECT s.n FROM identity.list_state AS s WHERE s.one) THEN
        RAISE EXCEPTION 'a list has the number of the state' USING ERRCODE = 'WC003';
    END IF;
    NEW.made_at := statement_timestamp();
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE OR DELETE ON identity.signed_list
    FOR EACH ROW EXECUTE FUNCTION identity.guard_signed_list();
ALTER TABLE identity.signed_list ENABLE ALWAYS TRIGGER guard;
SELECT kit.keep('identity.signed_list', 'passing');
