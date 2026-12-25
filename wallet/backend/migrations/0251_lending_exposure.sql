-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What a borrower owes or has reserved, against the limits of LND-006. The role of the module
-- cannot write a row: only the functions below do, under a lock of the borrower (LND-007).

CREATE TABLE lending.exposure (
    reference text PRIMARY KEY CHECK (reference ~ '^(app|lon)_[0-9a-z]{26}$'),
    borrower text NOT NULL CHECK (borrower ~ '^pty_[0-9a-z]{26}$'),
    exposure_group text NOT NULL CHECK (exposure_group ~ '^[a-z][a-z0-9_]{0,39}$'),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    amount_minor bigint NOT NULL CHECK (amount_minor > 0),
    state text NOT NULL CHECK (state IN ('reserved', 'loan', 'released')),
    cause_id uuid NOT NULL
);
CREATE INDEX exposure_live ON lending.exposure (borrower, currency)
    INCLUDE (exposure_group, amount_minor) WHERE state <> 'released';
SELECT kit.keep('lending.exposure', 'state');
REVOKE INSERT, UPDATE ON lending.exposure FROM lending_write;

CREATE FUNCTION lending.guard_exposure() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'reserved' THEN
            RAISE EXCEPTION 'an exposure begins reserved' USING ERRCODE = 'WC003';
        END IF;
    ELSIF (NEW.reference, NEW.borrower, NEW.exposure_group, NEW.currency)
            IS DISTINCT FROM (OLD.reference, OLD.borrower, OLD.exposure_group, OLD.currency)
        OR NEW.amount_minor > OLD.amount_minor OR OLD.state = 'released'
        OR (OLD.state = 'loan' AND NEW.state = 'reserved') THEN
        RAISE EXCEPTION 'an exposure does not change so' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON lending.exposure
    FOR EACH ROW EXECUTE FUNCTION lending.guard_exposure();
ALTER TABLE lending.exposure ENABLE ALWAYS TRIGGER guard;

-- Orders everything that counts what one borrower owes or has open.
CREATE FUNCTION lending.lock_borrower(p_borrower text) RETURNS void
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    SELECT pg_advisory_xact_lock(7401, hashtext(p_borrower));
$$;
REVOKE ALL ON FUNCTION lending.lock_borrower(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION lending.lock_borrower(text) TO lending_write;

-- Reserves up to the wanted amount within both limits, and nothing below the minimum.
-- possible is what was still free; granted is empty where that is below the minimum.
CREATE FUNCTION lending.reserve(p_reference text, p_borrower text, p_group text, p_currency text,
    p_wanted bigint, p_minimum bigint, p_group_limit bigint, p_total_limit bigint,
    OUT granted bigint, OUT possible bigint
) LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    total numeric;
    grouped numeric;
    held lending.exposure;
BEGIN
    IF p_minimum <= 0 OR p_minimum > p_wanted OR p_group_limit < 0 OR p_total_limit < 0 THEN
        RAISE EXCEPTION 'no reservation of this form' USING ERRCODE = 'WC003';
    END IF;
    PERFORM lending.lock_borrower(p_borrower);
    SELECT e.* INTO held FROM lending.exposure AS e WHERE e.reference = p_reference;
    IF held.reference IS NOT NULL THEN
        -- A repeat gets what it has; another borrower or a released reference gets nothing.
        possible := 0;
        IF held.borrower = p_borrower AND held.state = 'reserved' THEN
            granted := held.amount_minor;
            possible := held.amount_minor;
        END IF;
        RETURN;
    END IF;
    SELECT coalesce(sum(e.amount_minor), 0),
        coalesce(sum(e.amount_minor) FILTER (WHERE e.exposure_group = p_group), 0)
    INTO total, grouped FROM lending.exposure AS e
    WHERE e.borrower = p_borrower AND e.currency = p_currency AND e.state <> 'released';
    possible := greatest(least(p_group_limit - grouped, p_total_limit - total), 0);
    IF least(p_wanted, possible) >= p_minimum THEN
        granted := least(p_wanted, possible);
        INSERT INTO lending.exposure
            (reference, borrower, exposure_group, currency, amount_minor, state)
        VALUES (p_reference, p_borrower, p_group, p_currency, granted, 'reserved');
    END IF;
END;
$$;
REVOKE ALL ON FUNCTION lending.reserve(text, text, text, text, bigint, bigint, bigint, bigint)
    FROM PUBLIC;
GRANT EXECUTE ON FUNCTION lending.reserve(text, text, text, text, bigint, bigint, bigint, bigint)
    TO lending_write;

-- Frees what was reserved and became no loan.
CREATE FUNCTION lending.release(p_reference text) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE lending.exposure SET state = 'released'
    WHERE reference = p_reference AND state = 'reserved';
    RETURN FOUND;
END;
$$;
REVOKE ALL ON FUNCTION lending.release(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION lending.release(text) TO lending_write;
