-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Once a module has been told that no movement can follow a quote, none does (MOV-096), also
-- where a submission that began before the end of the quote is still under way.

CREATE TABLE movement.quote_closed (
    quote_id uuid PRIMARY KEY REFERENCES movement.quote (id),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.quote_closed', 'history');

CREATE FUNCTION movement.guard_closed() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT FROM movement.quote_closed AS c WHERE c.quote_id = NEW.quote_id) THEN
        RAISE EXCEPTION 'the quote is closed' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER d_closed BEFORE INSERT ON movement.movement
    FOR EACH ROW EXECUTE FUNCTION movement.guard_closed();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER d_closed;

-- Closes a quote that has ended without a movement. The lock waits for a submission that
-- holds the quote; false if a movement follows it.
CREATE FUNCTION movement.close_quote(p_quote uuid, p_now bigint)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM movement.quote AS q WHERE q.id = p_quote AND q.expires_ms <= p_now FOR UPDATE;
    IF NOT FOUND OR EXISTS (SELECT FROM movement.movement AS m WHERE m.quote_id = p_quote) THEN
        RETURN false;
    END IF;
    INSERT INTO movement.quote_closed (quote_id) VALUES (p_quote) ON CONFLICT DO NOTHING;
    RETURN true;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON movement.quote_closed FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION movement.close_quote(uuid, bigint) TO movement_write;
