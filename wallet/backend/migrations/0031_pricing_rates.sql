-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Exchange rates, their suspension, reference rates and the open position of each currency.
-- A rate is never changed; only a waiting one becomes usable, by two people.

CREATE TABLE pricing.rate_pairs (
    base text NOT NULL CHECK (base ~ '^[A-Z]{3}$' AND base <> 'XXX'),
    quote text NOT NULL CHECK (quote ~ '^[A-Z]{3}$' AND quote <> 'XXX'),
    suspended_at timestamptz,
    suspended_by text CHECK (length(suspended_by) BETWEEN 1 AND 64),
    cause_id uuid NOT NULL,
    PRIMARY KEY (base, quote),
    CHECK (base <> quote),
    CHECK ((suspended_at IS NULL) = (suspended_by IS NULL))
);
-- One direction of a pair only, so that the inverse comes from the same mid rate.
CREATE UNIQUE INDEX rate_pairs_once
    ON pricing.rate_pairs (least(base, quote), greatest(base, quote));
SELECT kit.keep('pricing.rate_pairs', 'state');

CREATE TABLE pricing.rates (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    base text NOT NULL,
    quote text NOT NULL,
    mid text NOT NULL CHECK (mid ~ '^[0-9]{1,18}(\.[0-9]{1,12})?$' AND mid ~ '[1-9]'),
    source text NOT NULL CHECK (length(source) BETWEEN 1 AND 64),
    read_at timestamptz NOT NULL,
    ends_at timestamptz NOT NULL,
    state text NOT NULL CHECK (state IN ('usable', 'waiting')),
    -- `pricing.rateMaxJump` in parts of a million.
    max_jump bigint NOT NULL CHECK (max_jump BETWEEN 5000 AND 500000),
    requested_by text CHECK (length(requested_by) BETWEEN 1 AND 64),
    confirmed_by text CHECK (length(confirmed_by) BETWEEN 1 AND 64),
    cause_id uuid NOT NULL,
    FOREIGN KEY (base, quote) REFERENCES pricing.rate_pairs,
    CHECK (ends_at > read_at),
    CONSTRAINT rates_two CHECK ((requested_by IS NULL) = (confirmed_by IS NULL)
        AND requested_by IS DISTINCT FROM confirmed_by OR
        requested_by IS NULL AND confirmed_by IS NULL)
);
CREATE INDEX rates_newest ON pricing.rates (base, quote, read_at DESC, id DESC);
SELECT kit.keep('pricing.rates', 'state');

-- A rate that no two people stand for waits if it is too far from the last usable one.
CREATE FUNCTION pricing.guard_rate() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    previous numeric;
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF OLD.state = 'waiting' AND NEW.state = 'usable' AND NEW.confirmed_by IS NOT NULL
            AND to_jsonb(NEW) - '{state,requested_by,confirmed_by,cause_id}'::text[]
                = to_jsonb(OLD) - '{state,requested_by,confirmed_by,cause_id}'::text[] THEN
            RETURN NEW;
        END IF;
        RAISE EXCEPTION 'a rate is not changed'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'rates_fixed';
    END IF;
    PERFORM FROM pricing.rate_pairs AS p
        WHERE p.base = NEW.base AND p.quote = NEW.quote FOR UPDATE;
    SELECT r.mid::numeric INTO previous FROM pricing.rates AS r
        WHERE r.base = NEW.base AND r.quote = NEW.quote AND r.state = 'usable'
        ORDER BY r.read_at DESC, r.id DESC LIMIT 1;
    NEW.state := CASE WHEN NEW.confirmed_by IS NULL
            AND abs(NEW.mid::numeric - previous) * 1000000 > previous * NEW.max_jump
        THEN 'waiting' ELSE 'usable' END;
    RETURN NEW;
END;
$$;
CREATE TRIGGER rate_guarded BEFORE INSERT OR UPDATE ON pricing.rates
    FOR EACH ROW EXECUTE FUNCTION pricing.guard_rate();
ALTER TABLE pricing.rates ENABLE ALWAYS TRIGGER rate_guarded;

CREATE TABLE pricing.reference_rates (
    day date NOT NULL,
    base text NOT NULL CHECK (base ~ '^[A-Z]{3}$'),
    quote text NOT NULL CHECK (quote ~ '^[A-Z]{3}$' AND quote <> base),
    mid text NOT NULL CHECK (mid ~ '^[0-9]{1,18}(\.[0-9]{1,12})?$' AND mid ~ '[1-9]'),
    cause_id uuid NOT NULL,
    PRIMARY KEY (day, base, quote)
);
SELECT kit.keep('pricing.reference_rates', 'history');

CREATE TABLE pricing.positions (
    currency text PRIMARY KEY CHECK (currency ~ '^[A-Z]{3}$' AND currency <> 'XXX'),
    units bigint NOT NULL DEFAULT 0,
    cause_id uuid NOT NULL
);
SELECT kit.keep('pricing.positions', 'state');
CREATE TABLE pricing.position_entries (
    movement_id uuid NOT NULL,
    currency text NOT NULL REFERENCES pricing.positions,
    units bigint NOT NULL CHECK (units <> 0),
    cause_id uuid NOT NULL,
    PRIMARY KEY (movement_id, currency)
);
SELECT kit.keep('pricing.position_entries', 'history');

CREATE FUNCTION pricing.guard_position() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF current_user = 'wallet_owner' OR (TG_OP = 'INSERT' AND NEW.units = 0)
        OR (TG_OP = 'UPDATE' AND (NEW.currency, NEW.units) = (OLD.currency, OLD.units)) THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'a position is changed by its entries only'
        USING ERRCODE = 'insufficient_privilege';
END;
$$;
CREATE TRIGGER units_guarded BEFORE INSERT OR UPDATE ON pricing.positions
    FOR EACH ROW EXECUTE FUNCTION pricing.guard_position();
ALTER TABLE pricing.positions ENABLE ALWAYS TRIGGER units_guarded;

CREATE FUNCTION pricing.take_position() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE pricing.positions AS p SET units = p.units + NEW.units WHERE p.currency = NEW.currency;
    RETURN NEW;
END;
$$;
CREATE TRIGGER position_taken AFTER INSERT ON pricing.position_entries
    FOR EACH ROW EXECUTE FUNCTION pricing.take_position();
ALTER TABLE pricing.position_entries ENABLE ALWAYS TRIGGER position_taken;
