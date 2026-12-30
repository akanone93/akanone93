-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Own limits, chosen hours and temporary limits. A change never allows more than what held at
-- its moment; more is allowed only as a waiting value with a start that is not before the change.

CREATE TABLE pricing.own_limits (
    party text NOT NULL CHECK (length(party) BETWEEN 1 AND 64),
    group_code text NOT NULL CHECK (length(group_code) BETWEEN 1 AND 64),
    period text NOT NULL CHECK (period IN ('movement', 'day')),
    -- Nothing stands for no own limit.
    amount bigint CONSTRAINT own_limits_amount CHECK (amount >= 0),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$' AND currency <> 'XXX'),
    waiting_amount bigint CHECK (waiting_amount >= 0),
    waiting_from timestamptz,
    changed_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (party, group_code, period),
    CHECK (waiting_amount IS NULL OR waiting_from IS NOT NULL)
);
SELECT kit.keep('pricing.own_limits', 'state');

CREATE TABLE pricing.own_hours (
    party text NOT NULL CHECK (length(party) BETWEEN 1 AND 64),
    limit_code text NOT NULL CHECK (length(limit_code) BETWEEN 1 AND 70),
    from_minute integer NOT NULL CHECK (from_minute BETWEEN 0 AND 1439),
    to_minute integer NOT NULL CHECK (to_minute BETWEEN 0 AND 1439),
    waiting_from_minute integer CHECK (waiting_from_minute BETWEEN 0 AND 1439),
    waiting_from timestamptz,
    changed_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (party, limit_code),
    CHECK (from_minute <> to_minute AND waiting_from_minute IS DISTINCT FROM to_minute),
    CHECK ((waiting_from_minute IS NULL) = (waiting_from IS NULL))
);
SELECT kit.keep('pricing.own_hours', 'state');

CREATE FUNCTION pricing.guard_own_limit() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held bigint;
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF (NEW.party, NEW.group_code, NEW.period, NEW.currency)
            IS DISTINCT FROM (OLD.party, OLD.group_code, OLD.period, OLD.currency) THEN
            RAISE EXCEPTION 'name of an own limit' USING ERRCODE = 'insufficient_privilege';
        END IF;
        held := CASE WHEN OLD.waiting_from <= NEW.changed_at THEN OLD.waiting_amount
            ELSE OLD.amount END;
        IF coalesce(NEW.amount, 9223372036854775807) > coalesce(held, 9223372036854775807) THEN
            RAISE EXCEPTION 'a raise has to wait'
                USING ERRCODE = 'check_violation', CONSTRAINT = 'own_limits_raise';
        END IF;
    END IF;
    IF NEW.waiting_from < NEW.changed_at AND (TG_OP = 'INSERT'
        OR (NEW.waiting_amount, NEW.waiting_from)
            IS DISTINCT FROM (OLD.waiting_amount, OLD.waiting_from)) THEN
        RAISE EXCEPTION 'a raise starts in the past'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'own_limits_raise';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER raise_guarded BEFORE INSERT OR UPDATE ON pricing.own_limits
    FOR EACH ROW EXECUTE FUNCTION pricing.guard_own_limit();
ALTER TABLE pricing.own_limits ENABLE ALWAYS TRIGGER raise_guarded;

-- All choices of a limit end at the same minute, so fewer minutes of length allow more.
CREATE FUNCTION pricing.guard_own_hours() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held integer;
BEGIN
    IF TG_OP = 'UPDATE' THEN
        held := CASE WHEN OLD.waiting_from <= NEW.changed_at THEN OLD.waiting_from_minute
            ELSE OLD.from_minute END;
        IF (NEW.party, NEW.limit_code, NEW.to_minute)
                IS DISTINCT FROM (OLD.party, OLD.limit_code, OLD.to_minute)
            OR (NEW.to_minute - NEW.from_minute + 1440) % 1440
                < (OLD.to_minute - held + 1440) % 1440 THEN
            RAISE EXCEPTION 'a wider choice has to wait'
                USING ERRCODE = 'check_violation', CONSTRAINT = 'own_hours_wider';
        END IF;
    END IF;
    IF NEW.waiting_from < NEW.changed_at AND (TG_OP = 'INSERT'
        OR (NEW.waiting_from_minute, NEW.waiting_from)
            IS DISTINCT FROM (OLD.waiting_from_minute, OLD.waiting_from)) THEN
        RAISE EXCEPTION 'a choice starts in the past'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'own_hours_wider';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER wider_guarded BEFORE INSERT OR UPDATE ON pricing.own_hours
    FOR EACH ROW EXECUTE FUNCTION pricing.guard_own_hours();
ALTER TABLE pricing.own_hours ENABLE ALWAYS TRIGGER wider_guarded;

CREATE TABLE pricing.temporary_limits (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    party text NOT NULL CHECK (length(party) BETWEEN 1 AND 64),
    limit_code text NOT NULL CHECK (length(limit_code) BETWEEN 1 AND 70),
    maximum bigint NOT NULL CHECK (maximum > 0),
    -- XXX for a limit on a number.
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    from_at timestamptz NOT NULL,
    until_at timestamptz NOT NULL,
    reason text NOT NULL CHECK (length(btrim(reason)) BETWEEN 1 AND 500),
    requested_by text NOT NULL CHECK (length(requested_by) BETWEEN 1 AND 64),
    confirmed_by text NOT NULL CHECK (length(confirmed_by) BETWEEN 1 AND 64),
    cause_id uuid NOT NULL,
    CONSTRAINT temporary_limits_time CHECK (until_at > from_at AND until_at < 'infinity'),
    CONSTRAINT temporary_limits_two CHECK
        (requested_by <> confirmed_by AND requested_by <> party AND confirmed_by <> party)
);
CREATE INDEX temporary_limits_by_party
    ON pricing.temporary_limits (party, limit_code, from_at DESC);
SELECT kit.keep('pricing.temporary_limits', 'history');
