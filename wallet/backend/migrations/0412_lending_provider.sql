-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Loans that a lender keeps (LND-151, LND-152): asked for at most once, paid out only when the
-- lender has made them, and copied when they are shown.

CREATE TABLE lending.creation (
    loan_id text PRIMARY KEY REFERENCES lending.loan (id),
    approval_id text CHECK (approval_id ~ '^apr_[0-9a-z]{26}$'),
    approved_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    -- Written before the one creation is sent; from here the lender is only asked.
    sent boolean NOT NULL DEFAULT false,
    state text NOT NULL DEFAULT 'waiting'
        CHECK (state IN ('waiting', 'created', 'refused', 'never_received')),
    provider_ref text UNIQUE CHECK (length(provider_ref) BETWEEN 1 AND 64),
    lines jsonb,
    cause_id uuid NOT NULL,
    CHECK (state = 'waiting' OR sent),
    CHECK ((state = 'created') = (provider_ref IS NOT NULL)),
    CHECK ((state = 'created') = (lines IS NOT NULL))
);
SELECT kit.keep('lending.creation', 'state');

CREATE FUNCTION lending.guard_creation() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held lending.loan;
BEGIN
    SELECT l.* INTO held FROM lending.loan AS l WHERE l.id = NEW.loan_id;
    IF TG_OP = 'INSERT' THEN
        IF held.state <> 'accepted' OR NEW.sent OR NEW.state <> 'waiting' THEN
            RAISE EXCEPTION 'a creation follows an accepted loan' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.loan_id, NEW.approval_id, NEW.approved_at)
            IS DISTINCT FROM (OLD.loan_id, OLD.approval_id, OLD.approved_at)
        OR (OLD.sent AND NOT NEW.sent) OR OLD.state <> 'waiting'
        OR held.state <> 'disbursing' THEN
        RAISE EXCEPTION 'the answer of the lender stays' USING ERRCODE = 'WC003';
    END IF;
    -- The principal of the lender is the one that was signed.
    IF NEW.state = 'created' AND held.principal IS DISTINCT FROM (
            SELECT sum((r ->> 'principal')::bigint) FROM jsonb_array_elements(NEW.lines) AS r) THEN
        RAISE EXCEPTION 'the lender made another loan' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON lending.creation
    FOR EACH ROW EXECUTE FUNCTION lending.guard_creation();
ALTER TABLE lending.creation ENABLE ALWAYS TRIGGER guard;

-- Money leaves only for a loan that the lender has made; one that it may have made stays.
CREATE FUNCTION lending.guard_created() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    made text;
BEGIN
    SELECT c.state INTO made FROM lending.creation AS c WHERE c.loan_id = NEW.id;
    IF made = 'waiting' OR (made <> 'created' AND NEW.state = 'active') THEN
        RAISE EXCEPTION 'the lender has not answered' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER created BEFORE UPDATE OF state ON lending.loan
    FOR EACH ROW WHEN (OLD.state = 'disbursing' AND NEW.state <> 'disbursing')
    EXECUTE FUNCTION lending.guard_created();
ALTER TABLE lending.loan ENABLE ALWAYS TRIGGER created;

-- The last copy of a loan; what the lender keeps is what counts.
CREATE TABLE lending.copy (
    loan_id text PRIMARY KEY REFERENCES lending.creation (loan_id),
    content jsonb NOT NULL,
    as_of timestamptz NOT NULL,
    read_at timestamptz,
    cause_id uuid NOT NULL
);
SELECT kit.keep('lending.copy', 'state');
